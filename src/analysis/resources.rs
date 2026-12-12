use super::{AnalysisConfig, classify::is_error, fraction, latency, status};
use crate::{Event, ResourceRef};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Bucket<'a> {
    reference: Option<&'a ResourceRef>,
    events: usize,
    errors: usize,
    requests: usize,
    failed: usize,
    samples: Vec<(f64, u64)>,
    failures: Vec<u64>,
    examples: Vec<u64>,
}
#[derive(Serialize)]
pub struct Row<'a> {
    key: &'a str,
    kind: &'a str,
    id: &'a str,
    events: usize,
    requests: usize,
    failed: usize,
    errors: usize,
    error_rate: Option<f64>,
    p95: Option<f64>,
    samples: usize,
    state: &'static str,
    reasons: Vec<&'static str>,
    evidence: Vec<u64>,
}
/// Counts describe observations associated with a resource, not fault attribution.
pub fn summarize<'a>(events: &'a [Event], cfg: &AnalysisConfig) -> Vec<Row<'a>> {
    let mut buckets = BTreeMap::<&str, Bucket>::new();
    for e in events {
        let mut seen = BTreeSet::new();
        for r in &e.resources {
            if r.key.is_empty() || !seen.insert(&r.key) {
                continue;
            }
            let b = buckets.entry(&r.key).or_default();
            b.reference.get_or_insert(r);
            b.events += 1;
            if let Some(s) = status(e) {
                b.requests += 1;
                if s >= 400 {
                    b.failed += 1;
                    if b.failures.len() < 3 {
                        b.failures.push(e.id)
                    }
                }
            }
            if is_error(e) {
                b.errors += 1;
                if b.examples.len() < 3 {
                    b.examples.push(e.id)
                }
            }
            if let Some(ms) = latency(e) {
                b.samples.push((ms, e.id))
            }
        }
    }
    let mut rows = Vec::with_capacity(buckets.len());
    for (key, mut b) in buckets {
        let Some(r) = b.reference else { continue };
        b.samples
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let samples = b.samples.len();
        let p95_record = (samples > 0).then(|| b.samples[(95 * samples).div_ceil(100) - 1]);
        let p95 = p95_record.map(|p| p.0);
        let error_rate = fraction(b.failed, b.requests);
        let mut reasons = Vec::new();
        let mut evidence = Vec::new();
        if b.requests >= cfg.min_requests
            && error_rate.is_some_and(|rate| rate >= cfg.error_threshold_pct)
        {
            reasons.push("http_error_rate");
            evidence.extend(b.failures.iter().take(2));
        }
        if let Some((_, id)) =
            p95_record.filter(|(ms, _)| samples >= cfg.min_requests && *ms > cfg.latency_limit_ms)
        {
            reasons.push("p95_latency");
            if !evidence.contains(&id) {
                evidence.push(id)
            }
        }
        if evidence.is_empty() {
            evidence = b.examples
        }
        let state = if !reasons.is_empty() {
            "abnormal"
        } else if b.requests >= cfg.min_requests || samples >= cfg.min_requests {
            "observed"
        } else {
            "unknown"
        };
        rows.push(Row {
            key,
            kind: &r.kind,
            id: &r.id,
            events: b.events,
            requests: b.requests,
            failed: b.failed,
            errors: b.errors,
            error_rate,
            p95,
            samples,
            state,
            reasons,
            evidence,
        });
    }
    rows.sort_by(|a, b| {
        a.state
            .cmp(b.state)
            .then_with(|| {
                b.error_rate
                    .partial_cmp(&a.error_rate)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then(b.errors.cmp(&a.errors))
            .then(a.key.cmp(b.key))
    });
    rows
}
