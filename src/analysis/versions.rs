//! Scoped comparisons over retained HTTP observations. Timestamps never
//! assign a version. Request counts from distinct formats stay separate.
use super::{AnalysisConfig, fraction, latency, status, traces::scope};
use crate::Event;
use chrono::Duration;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_COMPARISONS: usize = 128;
const EVIDENCE: usize = 5;

#[derive(Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
struct Service<'a> {
    name: &'a str,
    env: &'a str,
    account: &'a str,
    region: &'a str,
}

impl<'a> Service<'a> {
    fn of(e: &'a Event) -> Self {
        let (env, account) = scope(e);
        let name = e
            .tags
            .get("service")
            .map(String::as_str)
            .unwrap_or(&e.service);
        Self {
            name,
            env,
            account,
            region: &e.region,
        }
    }

    fn label(&self, format: &str) -> Value {
        json!({"service":self.name,"env":self.env,"account":self.account,"region":self.region,"format":format})
    }
}

fn version(e: &Event) -> Option<&str> {
    e.tags
        .get("version")
        .map(String::as_str)
        .filter(|v| !matches!(v.trim(), "" | "-"))
}

/// The caller passes only HTTP records. Keep samples of failures first and
/// calculate nearest-rank P95 over measured latencies only.
fn measure(events: &[&Event]) -> Value {
    let requests = events.len();
    let failed = events
        .iter()
        .filter(|e| status(e).is_some_and(|s| s >= 400))
        .count();
    let mut ids = Vec::new();
    for failure in [true, false] {
        for e in events {
            if ids.len() >= EVIDENCE {
                break;
            }
            if status(e).is_some_and(|s| s >= 400) == failure {
                ids.push(e.id)
            }
        }
    }
    let mut samples: Vec<_> = events.iter().filter_map(|e| latency(e)).collect();
    let n = samples.len();
    let p95 = (n > 0).then(|| {
        *samples
            .select_nth_unstable_by((n * 95).div_ceil(100) - 1, f64::total_cmp)
            .1
    });
    json!({"requests":requests,"failed":failed,"error_rate":fraction(failed,requests),
        "latency_samples":n,"p95_ms":p95,"evidence":ids})
}

/// Window comparisons require normalized events sorted by UTC. A deployment
/// without a matching request stream is retained as an empty comparison.
pub fn versions(events: &[Event], cfg: &AnalysisConfig) -> Value {
    let mut streams: BTreeMap<_, BTreeMap<&str, Vec<&Event>>> = BTreeMap::new();
    let mut groups: BTreeMap<_, Vec<&Event>> = BTreeMap::new();
    let mut known = BTreeSet::new();
    let mut changes = Vec::new();
    let mut untimed = 0usize;
    for e in events {
        let service = Service::of(e);
        if matches!(
            e.kind.as_str(),
            "deploy_start" | "deploy_end" | "deploy_failed" | "rollback"
        ) {
            match e.utc {
                Some(at) => changes.push((at, e, service)),
                None => untimed += 1,
            }
        }
        if status(e).is_none() {
            continue;
        }
        let format = e.format.as_str();
        if e.utc.is_some() {
            streams
                .entry(service)
                .or_default()
                .entry(format)
                .or_default()
                .push(e)
        }
        if version(e).is_some() {
            known.insert((service, format));
        }
        groups
            .entry((service, format, version(e)))
            .or_default()
            .push(e);
    }
    let groups: Vec<_> = groups
        .into_iter()
        .filter(|((s, f, _), _)| known.contains(&(*s, *f)))
        .map(|((s, f, v), rows)| {
            let mut group = s.label(f);
            group["version"] = json!(v);
            group["metrics"] = measure(&rows);
            group
        })
        .collect();
    let seconds = cfg.window_seconds.min(86400);
    let span = Duration::seconds(seconds as i64);
    let mut comparisons = Vec::new();
    let mut truncated = false;
    'deployments: for (at, e, service) in changes {
        let start = at.checked_sub_signed(span);
        let end = at.checked_add_signed(span);
        let found = streams.get(&service);
        let sources = found
            .into_iter()
            .flatten()
            .map(|(&f, rows)| (f, rows.as_slice()))
            .chain(found.is_none().then_some(("", &[][..])));
        for (format, rows) in sources {
            if comparisons.len() == MAX_COMPARISONS {
                truncated = true;
                break 'deployments;
            }
            let left = start.map_or(0, |t| rows.partition_point(|e| e.utc < Some(t)));
            let mid = rows.partition_point(|e| e.utc < Some(at));
            let right = end.map_or(rows.len(), |t| rows.partition_point(|e| e.utc < Some(t)));
            let before = measure(&rows[left..mid]);
            let after = measure(&rows[mid..right]);
            let delta = before["error_rate"]
                .as_f64()
                .zip(after["error_rate"].as_f64())
                .map(|(a, b)| b - a);
            comparisons.push(json!({
                "scope":service.label(format),"id":e.id,"at":at,"from":start,"to":end,
                "before":before,"after":after,"delta_pp":delta
            }));
        }
    }
    json!({"groups":groups,"deployments":comparisons,"window_seconds":seconds,
         "untimed_deployments":untimed,"truncated":truncated})
}
