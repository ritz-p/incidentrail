//! Peer rates are computed without the candidate in the reference population.
use super::{AnalysisConfig, Event, Map, Scope, Set, fraction, is_error, service, status};
use serde::Serialize;

type Cohort<'a> = (Scope<'a>, &'a str, &'a str, &'a str, &'a str);

fn cohort<'a>(e: &'a Event, kind: &'a str) -> Cohort<'a> {
    let route = e
        .resources
        .iter()
        .find(|r| r.kind == "target_group")
        .map_or("", |r| r.key.as_str());
    (Scope::of(e), service(e), &e.format, kind, route)
}

#[derive(Default)]
struct Totals<'a> {
    observations: usize,
    errors: usize,
    failures: Vec<(&'a str, u64)>,
    healthy: Vec<(&'a str, u64)>,
}

#[derive(Default)]
pub(in crate::analysis) struct Peers<'a>(Map<Cohort<'a>, Totals<'a>>);

fn backend(kind: &str) -> bool {
    matches!(
        kind,
        "ecs_task" | "container" | "target" | "instance" | "pod"
    )
}

impl<'a> Peers<'a> {
    pub(in crate::analysis) fn new(events: &'a [Event]) -> Self {
        let mut peers = Self::default();
        for e in events {
            let mut keys = Set::new();
            for r in &e.resources {
                if !backend(&r.kind) || r.key.is_empty() || !keys.insert(&r.key) {
                    continue;
                }
                let totals = peers.0.entry(cohort(e, &r.kind)).or_default();
                totals.observations += 1;
                let samples = if is_error(e) {
                    totals.errors += 1;
                    &mut totals.failures
                } else {
                    &mut totals.healthy
                };
                // Two distinct keys suffice to find an example other than self.
                if samples.len() < 2 && !samples.iter().any(|(k, _)| *k == r.key) {
                    samples.push((&r.key, e.id));
                }
            }
        }
        peers
    }

    pub(in crate::analysis) fn assess(
        &self,
        rows: &[&'a Event],
        key: &str,
        errors: usize,
        cfg: &AnalysisConfig,
    ) -> Assessment<'a> {
        let first = rows[0];
        let kind = first
            .resources
            .iter()
            .find(|r| !key.is_empty() && r.key == key)
            .map_or("", |r| r.kind.as_str());
        let group = cohort(first, kind);
        let totals = self
            .0
            .get(&group)
            .filter(|_| rows.iter().all(|e| cohort(e, kind) == group));
        let mut other = 0;
        let mut other_errors = 0;
        let mut counterexamples = vec![];
        let mut support = vec![];
        if let Some(t) = totals {
            other = t.observations - rows.len();
            other_errors = t.errors - errors;
            if let Some((_, id)) = t.failures.iter().find(|(k, _)| *k != key) {
                counterexamples.push(*id);
            }
            if let Some((_, id)) = t.healthy.iter().find(|(k, _)| *k != key) {
                support.push(*id);
            }
        }
        if let Some(e) = rows
            .iter()
            .find(|e| !is_error(e) && status(e).is_some_and(|s| (200..300).contains(&s)))
        {
            counterexamples.push(e.id);
        }
        let mut direct = 0;
        for e in rows.iter().filter(|e| is_error(e)) {
            let target = e
                .metadata
                .get("target_status")
                .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
            if e.format == "alb" {
                if matches!(target, Some(200..=299)) {
                    if counterexamples.len() < 3 {
                        counterexamples.push(e.id);
                    }
                } else if matches!(target, Some(500..=599)) {
                    direct += 1;
                    if direct == 1 {
                        support.push(e.id);
                    }
                }
            } else if status(e).is_none_or(|s| s >= 500) {
                direct += 1;
                if direct == 1 {
                    support.push(e.id);
                }
            }
        }
        let own_pct = fraction(errors, rows.len()).unwrap();
        let peer_pct = fraction(other_errors, other);
        let enough = rows.len().min(other) >= cfg.min_requests;
        let concentrated = backend(kind)
            && enough
            && errors >= 2
            && direct > 0
            && peer_pct
                .is_some_and(|p| own_pct >= 2. * p && own_pct - p >= cfg.error_threshold_pct);
        let role = if concentrated {
            "localized"
        } else if backend(kind)
            && !enough
            && direct >= 2
            && direct == rows.len()
            && other >= 2
            && other_errors == 0
            && !support.is_empty()
            && counterexamples.is_empty()
            && rows.iter().all(|e| e.utc.is_some())
        {
            // A small, completely separated canary is worth inspecting even
            // when it is below the threshold for a localized finding.
            "small_sample"
        } else if matches!(
            kind,
            "alb" | "nlb" | "target_group" | "api_gateway" | "cloudfront"
        ) {
            "impact"
        } else {
            "unresolved"
        };
        let mut missing = vec![];
        if key.is_empty() {
            missing.push("resource");
        }
        if other == 0 {
            missing.push("peers");
        }
        if !enough {
            missing.push("samples");
        }
        if direct == 0 {
            missing.push("server_error");
        }
        if rows.iter().any(|e| e.utc.is_none()) {
            missing.push("time");
        }
        let confidence = if concentrated
            && direct >= cfg.min_requests
            && counterexamples.is_empty()
            && missing.is_empty()
        {
            "strong"
        } else if concentrated {
            "moderate"
        } else {
            "limited"
        };
        Assessment {
            kind,
            observations: rows.len(),
            own_pct,
            peer_observations: other,
            peer_errors: other_errors,
            peer_pct,
            role,
            confidence,
            direct,
            missing,
            counterexamples,
            support,
        }
    }
}

#[derive(Serialize)]
pub(in crate::analysis) struct Assessment<'a> {
    pub(in crate::analysis) kind: &'a str,
    observations: usize,
    own_pct: f64,
    peer_observations: usize,
    peer_errors: usize,
    peer_pct: Option<f64>,
    pub(in crate::analysis) role: &'static str,
    confidence: &'static str,
    direct: usize,
    missing: Vec<&'static str>,
    counterexamples: Vec<u64>,
    pub(in crate::analysis) support: Vec<u64>,
}
