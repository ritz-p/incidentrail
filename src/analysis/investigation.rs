//! Deterministic investigation over retained, already masked observations.
use super::{
    AnalysisConfig, fraction, is_change, is_error, latency, status,
    traces::{scope, valid_id},
};
use crate::Event;
use chrono::{DateTime, Duration, Utc};
use regex::Regex;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap as Map, BTreeSet as Set},
    sync::LazyLock,
};

const LIMIT: usize = 128;
type Time = DateTime<Utc>;

#[derive(Clone, Copy, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Scope<'a> {
    env: &'a str,
    account: &'a str,
    region: &'a str,
}

impl<'a> Scope<'a> {
    pub(super) fn of(e: &'a Event) -> Self {
        let (env, account) = scope(e);
        Self {
            env,
            account,
            region: &e.region,
        }
    }
}

pub(super) fn service(e: &Event) -> &str {
    e.tags
        .get("service")
        .map(String::as_str)
        .filter(|s| valid_id(s))
        .unwrap_or(&e.service)
}

fn field<'a>(e: &'a Event, key: &str) -> Option<&'a str> {
    e.metadata
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| valid_id(s))
}

#[derive(Serialize)]
struct Edge<'a> {
    #[serde(flatten)]
    scope: Scope<'a>,
    from: &'a str,
    to: &'a str,
    basis: &'static str,
    count: usize,
    errors: usize,
    evidence: Vec<u64>,
}

fn dependencies<'a>(events: &'a [Event]) -> Vec<Edge<'a>> {
    // A trace may have multiple observations for a span. Conflicting
    // owners make the parent ambiguous, even if encountered much later.
    let mut owners = Map::new();
    for e in events {
        if let Some(span) = e.tags.get("span_id").filter(|s| valid_id(s)) {
            if valid_id(&e.trace_id) && valid_id(service(e)) {
                let key = (Scope::of(e), &e.trace_id, span.as_str());
                let owner = owners.entry(key).or_insert(Some(e));
                if owner.is_some_and(|prev| service(prev) != service(e)) {
                    *owner = None;
                }
            }
        }
    }
    let mut edges = Map::new();
    for e in events {
        let scope = Scope::of(e);
        let name = service(e);
        if !valid_id(name) {
            continue;
        }
        let mut record = |from: &'a str, to: &'a str, basis: &'static str, parent: Option<u64>| {
            if from == to {
                return;
            }
            let edge = edges
                .entry((scope, from, to, basis))
                .or_insert_with(|| Edge {
                    scope,
                    from,
                    to,
                    basis,
                    count: 0,
                    errors: 0,
                    evidence: Vec::new(),
                });
            edge.count += 1;
            edge.errors += usize::from(is_error(e));
            if edge.evidence.len() < 4 {
                edge.evidence.extend(parent);
                edge.evidence.push(e.id);
            }
        };
        if let Some(to) = field(e, "peer_service") {
            record(name, to, "peer_service", None);
        }
        if let Some(parent) = field(e, "parent_span_id") {
            if let Some(Some(p)) = owners.get(&(scope, &e.trace_id, parent)) {
                record(service(p), name, "parent_span", Some(p.id));
            }
        }
    }
    let mut edges: Vec<_> = edges.into_values().collect();
    edges.sort_by_key(|edge| Reverse((edge.errors, edge.count)));
    edges
}

#[derive(Serialize)]
struct Step<'a> {
    service: &'a str,
    first: Time,
    id: u64,
    errors: usize,
    resources: Set<&'a str>,
}

#[derive(Serialize)]
struct Episode<'a> {
    #[serde(flatten)]
    scope: Scope<'a>,
    start: Time,
    end: Time,
    errors: usize,
    steps: Vec<Step<'a>>,
}

fn episodes<'a>(scope: Scope<'a>, rows: &[&'a Event], gap: Duration) -> Vec<Episode<'a>> {
    let mut out: Vec<Episode> = vec![];
    let mut names = Map::new();
    for &e in rows {
        let Some(at) = e.utc else { continue };
        if out.last().is_none_or(|p| at - p.end > gap) {
            names.clear();
            out.push(Episode {
                scope,
                start: at,
                end: at,
                errors: 0,
                steps: vec![],
            });
        }
        let episode = out.last_mut().unwrap();
        episode.end = at;
        episode.errors += 1;
        let name = service(e);
        let index = *names.entry(name).or_insert_with(|| {
            episode.steps.push(Step {
                service: name,
                first: at,
                id: e.id,
                errors: 0,
                resources: Set::new(),
            });
            episode.steps.len() - 1
        });
        let step = &mut episode.steps[index];
        step.errors += 1;
        for r in &e.resources {
            if !r.key.is_empty() {
                step.resources.insert(&r.key);
            }
        }
    }
    out
}

fn period<'a, 'b>(events: &'b [&'a Event], from: Time, to: Time) -> &'b [&'a Event] {
    let start = events.partition_point(|e| e.utc.is_some_and(|t| t < from));
    let end = events.partition_point(|e| e.utc.is_some_and(|t| t < to));
    &events[start..end]
}

#[derive(Serialize)]
struct Sample {
    from: Time,
    until: Time,
    events: usize,
    errors: usize,
    requests: usize,
    failed: usize,
    error_rate: Option<f64>,
    latency_samples: usize,
    p95: Option<f64>,
    evidence: Vec<u64>,
}

fn sample(events: &[&Event], from: Time, until: Time) -> Sample {
    let rows = period(events, from, until);
    let requests = rows.iter().filter(|e| status(e).is_some()).count();
    let failed = rows
        .iter()
        .filter(|e| status(e).is_some_and(|s| s >= 400))
        .count();
    let mut latencies: Vec<_> = rows
        .iter()
        .filter_map(|e| latency(e).map(|x| (x, e.id)))
        .collect();
    let n = latencies.len();
    let mut evidence = vec![];
    if let Some(e) = rows.iter().find(|e| is_error(e)).or(rows.first()) {
        evidence.push(e.id);
    }
    let p95 = (n > 0).then(|| {
        let (value, id) = *latencies
            .select_nth_unstable_by((n * 95).div_ceil(100) - 1, |a, b| {
                a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
            })
            .1;
        if !evidence.contains(&id) {
            evidence.push(id);
        }
        value
    });
    Sample {
        from,
        until,
        events: rows.len(),
        errors: rows.iter().filter(|e| is_error(e)).count(),
        requests,
        failed,
        error_rate: fraction(failed, requests),
        latency_samples: n,
        p95,
        evidence,
    }
}

#[derive(Serialize)]
struct Comparison<'a> {
    #[serde(flatten)]
    scope: Scope<'a>,
    service: &'a str,
    format: &'a str,
    anchor_id: u64,
    reference: &'static str,
    before: Sample,
    during: Sample,
    delta_pp: Option<f64>,
    delta_ms: Option<f64>,
    changes: Vec<&'static str>,
}

fn comparisons<'a>(
    events: &[&'a Event],
    window: Duration,
    cfg: &AnalysisConfig,
) -> Vec<Comparison<'a>> {
    let mut result = vec![];
    // Select the first error in the most recent run, so an older incident
    // can be present in the previous day's reference data.
    let mut anchor = None;
    let mut previous = None;
    for &e in events {
        if let Some(t) = e.utc.filter(|_| is_error(e)) {
            if previous.is_none_or(|p: Time| t - p >= window) {
                anchor = Some((t, e));
            }
            previous = Some(t);
        }
    }
    let Some((at, e)) = anchor else { return result };
    let Some(end) = at.checked_add_signed(window) else {
        return result;
    };
    for (reference, offset) in [("preceding", window), ("previous_day", Duration::days(1))] {
        let Some(from) = at.checked_sub_signed(offset) else {
            continue;
        };
        let before = sample(events, from, from + window);
        let during = sample(events, at, end);
        let delta_pp = during.error_rate.zip(before.error_rate).map(|(d, b)| d - b);
        let delta_ms = during.p95.zip(before.p95).map(|(d, b)| d - b);
        let mut changes = vec![];
        if before.requests.min(during.requests) >= cfg.min_requests
            && delta_pp.is_some_and(|d| d >= cfg.error_threshold_pct)
        {
            changes.push("error_rate");
        }
        if before.latency_samples.min(during.latency_samples) >= cfg.min_requests
            && during
                .p95
                .zip(before.p95)
                .is_some_and(|(d, b)| d > b && d >= 1.5 * b)
        {
            changes.push("p95");
        }
        result.push(Comparison {
            scope: Scope::of(e),
            service: service(e),
            format: &e.format,
            anchor_id: e.id,
            reference,
            before,
            during,
            delta_pp,
            delta_ms,
            changes,
        });
    }
    result
}

static VARIABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b[0-9a-f]{8,}(?:-[0-9a-f]+)*\b|(?:\d+\.){3}\d+|\d+|"(?:[^"\\]|\\.)*"|'[^']*'"#,
    )
    .unwrap()
});

pub(super) fn template(e: &Event) -> String {
    let msg: String = e.message.chars().take(512).collect();
    VARIABLE
        .replace_all(&msg, "<?>")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Serialize)]
struct Pattern<'a> {
    #[serde(flatten)]
    scope: Scope<'a>,
    service: &'a str,
    format: &'a str,
    kind: &'a str,
    code: &'a str,
    status: Option<u16>,
    template: String,
    total: usize,
    previous: usize,
    current: usize,
    state: &'static str,
    from: Option<Time>,
    evidence: Vec<u64>,
}

fn patterns<'a>(rows: &[&'a Event], window: Duration, cfg: &AnalysisConfig) -> Vec<Pattern<'a>> {
    let mut grouped = Map::new();
    let boundary = rows
        .iter()
        .rev()
        .find(|e| is_error(e) && e.utc.is_some())
        .and_then(|e| e.utc)
        .and_then(|t| t.checked_sub_signed(window));
    let previous = boundary.and_then(|t| t.checked_sub_signed(window));
    let mut coverage = [0, 0];
    for &e in rows {
        let current = e
            .utc
            .zip(boundary)
            .is_some_and(|(t, b)| t > b && t <= b + window);
        let prior = e
            .utc
            .zip(previous)
            .is_some_and(|(t, p)| t > p && t <= p + window);
        coverage[0] += usize::from(prior);
        coverage[1] += usize::from(current);
        if !is_error(e) {
            continue;
        }
        let key = (&e.kind, &e.error_code, e.status, template(e));
        let p = grouped.entry(key.clone()).or_insert_with(|| Pattern {
            scope: Scope::of(e),
            service: service(e),
            format: &e.format,
            kind: &e.kind,
            code: &e.error_code,
            status: e.status,
            template: key.3,
            total: 0,
            current: 0,
            previous: 0,
            state: "insufficient",
            from: boundary,
            evidence: vec![],
        });
        p.total += 1;
        if current && p.current == 0 || prior && p.previous == 0 || p.total == 1 {
            p.evidence.push(e.id);
        }
        p.current += usize::from(current);
        p.previous += usize::from(prior);
    }
    let mut result: Vec<_> = grouped.into_values().collect();
    if coverage.into_iter().min().unwrap() >= cfg.min_requests {
        for p in &mut result {
            p.state = if p.previous == 0 && p.current > 0 {
                "new_in_window"
            } else if p.current >= cfg.min_requests && p.current >= 2 * p.previous {
                "surge"
            } else {
                "other"
            };
        }
    }
    result
}

#[derive(Serialize)]
struct Candidate<'a> {
    attribution: super::diagnosis::Assessment<'a>,
    #[serde(flatten)]
    scope: Scope<'a>,
    service: &'a str,
    format: &'a str,
    resource_key: &'a str,
    resource_id: &'a str,
    errors: usize,
    requests: usize,
    failed: usize,
    error_rate: Option<f64>,
    first_error_id: u64,
    score: usize,
    reasons: Vec<&'static str>,
    evidence: Vec<u64>,
}

fn rank<'a>(events: &'a [Event], edges: &[Edge<'a>], cfg: &AnalysisConfig) -> Vec<Candidate<'a>> {
    let peers = super::diagnosis::Peers::new(events);
    let mut first = Map::new();
    let mut changes = Map::new();
    let mut services = Map::new();
    let mut groups: Map<_, Vec<_>> = Map::new();
    for e in events {
        let name = service(e);
        if !valid_id(name) {
            continue;
        }
        let scope = Scope::of(e);
        if is_error(e) {
            services.entry((scope, name)).or_insert(e.id);
            if let Some(t) = e.utc {
                first.entry(scope).or_insert(t);
            }
        }
        if is_change(e) && e.utc.is_some() {
            changes
                .entry((scope, name))
                .or_insert_with(Vec::new)
                .push(e);
        }
        let mut seen = Set::new();
        for r in &e.resources {
            if !r.key.is_empty() && seen.insert(&r.key) {
                groups
                    .entry((scope, name, &e.format, r.key.as_str(), r.id.as_str()))
                    .or_default()
                    .push(e);
            }
        }
        if seen.is_empty() {
            groups
                .entry((scope, name, &e.format, "", ""))
                .or_default()
                .push(e);
        }
    }
    // A service-level link is supporting context only. Both endpoints
    // must have errors. It does not identify the failing component.
    let mut linked = Map::new();
    for edge in edges {
        let from = (edge.scope, edge.from);
        let to = (edge.scope, edge.to);
        if let (Some(&source), Some(&target)) = (services.get(&from), services.get(&to)) {
            linked.entry(from).or_insert((edge, target));
            linked.entry(to).or_insert((edge, source));
        }
    }
    let mut ranking = vec![];
    for ((scope, name, format, resource_key, resource_id), rows) in groups {
        let mut bad = rows.iter().copied().filter(|e| is_error(e));
        let Some(initial) = bad.next() else { continue };
        let mut evidence = vec![initial.id];
        let mut reasons = vec![];
        let requests = rows.iter().filter(|e| status(e).is_some()).count();
        let failed = rows
            .iter()
            .filter(|e| status(e).is_some_and(|s| s >= 400))
            .count();
        let error_rate = fraction(failed, requests);
        let mut score = 0;
        let mut errors = 1;
        for e in bad {
            if errors < 3 {
                evidence.push(e.id);
            }
            errors += 1;
        }
        if errors >= 2 {
            score += 1;
            reasons.push("repeated_errors");
        }
        if requests >= cfg.min_requests && error_rate.is_some_and(|x| x >= cfg.error_threshold_pct)
        {
            score += 3;
            reasons.push("high_error_rate");
            if let Some(e) = rows.iter().find(|e| status(e).is_some_and(|s| s >= 400)) {
                evidence.push(e.id);
            }
        }
        if let Some(at) = initial.utc {
            if first.get(&scope) == Some(&at) {
                score += 1;
                reasons.push("early_error");
            }
            if let Some(history) = changes.get(&(scope, name)) {
                let n = history.partition_point(|e| e.utc < Some(at));
                if let Some(e) = history[..n].last() {
                    if e.utc.is_some_and(|t| {
                        at - t <= Duration::seconds(cfg.window_seconds.min(86400) as i64)
                    }) {
                        score += 1;
                        reasons.push("preceding_change");
                        evidence.push(e.id);
                    }
                }
            }
        }
        if let Some((edge, id)) = linked.get(&(scope, name)) {
            score += 2;
            reasons.push("linked_errors");
            evidence.extend(edge.evidence.iter().take(2).copied());
            evidence.push(*id);
        }
        let attribution = peers.assess(&rows, resource_key, errors, cfg);
        if matches!(attribution.role, "localized" | "small_sample") {
            evidence.extend(&attribution.support);
        }
        let mut seen = Set::new();
        evidence.retain(|id| seen.insert(*id));
        ranking.push(Candidate {
            attribution,
            scope,
            service: name,
            format,
            resource_key,
            resource_id,
            requests,
            failed,
            error_rate,
            errors,
            first_error_id: initial.id,
            score,
            reasons,
            evidence,
        });
    }
    ranking.sort_by_key(|c| {
        let a = &c.attribution;
        let localized = a.role == "localized";
        let preliminary = a.role == "small_sample";
        Reverse((
            localized,
            preliminary,
            (localized || preliminary) && a.kind == "ecs_task",
            c.score,
            a.role != "impact",
            c.errors,
        ))
    });
    ranking
}

pub fn investigate(events: &[Event], cfg: &AnalysisConfig) -> Value {
    let mut streams: Map<_, Vec<_>> = Map::new();
    let mut by_scope: Map<_, Vec<_>> = Map::new();
    let mut untimed_errors = 0;
    for e in events {
        let scope = Scope::of(e);
        if is_error(e) && e.utc.is_none() {
            untimed_errors += 1;
        }
        if valid_id(service(e)) {
            streams
                .entry((scope, service(e), &e.format))
                .or_default()
                .push(e);
            if is_error(e) && e.utc.is_some() {
                by_scope.entry(scope).or_default().push(e);
            }
        }
    }
    let window = Duration::seconds(cfg.window_seconds.clamp(1, 86400) as i64);
    let gap = Duration::seconds(cfg.proximity_seconds.min(86400) as i64);
    let mut edges = dependencies(events);
    let mut ranking = rank(events, &edges, cfg);
    let mut sequences: Vec<_> = by_scope
        .into_iter()
        .flat_map(|(s, rows)| episodes(s, &rows, gap))
        .collect();
    sequences.sort_by_key(|p| Reverse((p.steps.len(), p.errors, p.start)));
    let mut baselines = vec![];
    let mut signatures = vec![];
    for rows in streams.values() {
        baselines.extend(comparisons(rows, window, cfg));
        signatures.extend(patterns(rows, window, cfg));
    }
    baselines.sort_by_key(|c| Reverse((c.changes.len(), c.during.errors)));
    signatures.sort_by_key(|p| {
        Reverse((
            matches!(p.state, "new_in_window" | "surge"),
            p.current,
            p.total,
        ))
    });
    let totals = json!({"dependencies":edges.len(),"episodes":sequences.len(),"comparisons":baselines.len(),"patterns":signatures.len(),"ranking":ranking.len()});
    edges.truncate(LIMIT);
    sequences.truncate(LIMIT);
    baselines.truncate(LIMIT);
    signatures.truncate(LIMIT);
    ranking.truncate(LIMIT);
    json!({"dependencies":edges,"episodes":sequences,"comparisons":baselines,"patterns":signatures,"ranking":ranking,
        "totals":totals,"untimed_errors":untimed_errors,"window_seconds":window.num_seconds(),"proximity_seconds":gap.num_seconds(),
        "min_requests":cfg.min_requests,"threshold_pct":cfg.error_threshold_pct})
}
