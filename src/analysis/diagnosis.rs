//! Scoped observations, disjoint error groups and heuristics for data quality.
mod attribution;
mod timing;
use super::{
    AnalysisConfig, fraction,
    investigation::{Scope, service},
    is_error, status,
    traces::valid_id,
};
use crate::Event;
pub(super) use attribution::{Assessment, Peers};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeMap as Map, BTreeSet as Set},
};

const LIMIT: usize = 128;
type Time = DateTime<Utc>;

#[derive(Default, Serialize)]
struct Impact {
    events: usize,
    errors: usize,
    first_error: Option<u64>,
    first_success: Option<u64>,
}
impl Impact {
    fn add(&mut self, e: &Event) {
        self.events += 1;
        if is_error(e) {
            self.errors += 1;
            self.first_error.get_or_insert(e.id);
        } else if matches!(status(e), Some(200..=299)) {
            self.first_success.get_or_insert(e.id);
        }
    }
}

fn blast(rows: &[&Event]) -> Value {
    let mut services: Map<_, Impact> = Map::new();
    let mut resources: Map<_, Impact> = Map::new();
    let mut unknown = 0usize;
    for &e in rows {
        if valid_id(service(e)) {
            services.entry(service(e)).or_default().add(e);
        }
        let mut seen = Set::new();
        for r in &e.resources {
            if !r.key.is_empty() && seen.insert(&r.key) {
                resources.entry(&r.key).or_default().add(e);
            }
        }
        if seen.is_empty() && is_error(e) {
            unknown += 1;
        }
    }
    let n_services = services.len();
    let n_resources = resources.len();
    services.retain(|_, b| b.errors > 0);
    resources.retain(|_, b| b.errors > 0);
    json!({"services":services,"resources":resources,"total_services":n_services,
       "total_resources":n_resources,"errors_without_resource":unknown})
}

/// Trace IDs can span multiple requests, so they never deduplicate HTTP rows.
fn requests(rows: &[&Event]) -> Value {
    let mut keys = Map::new();
    let mut members: Vec<Vec<u64>> = vec![];
    let mut failed = Set::new();
    let mut ok = Set::new();
    let mut unknown = 0;
    let mut observations = 0;
    let mut raw_failed = 0;
    for &e in rows {
        let Some(code) = status(e) else { continue };
        observations += 1;
        let next = members.len();
        let group = if valid_id(&e.request_id) {
            *keys.entry(&e.request_id).or_insert(next)
        } else {
            unknown += 1;
            next
        };
        if group == next {
            members.push(vec![]);
        }
        members[group].push(e.id);
        if code >= 400 {
            failed.insert(group);
            raw_failed += 1;
        } else {
            ok.insert(group);
        }
    }
    let n = members.len();
    let mixed = failed.intersection(&ok).count();
    members.sort_by_key(|ids| Reverse(ids.len()));
    json!({"observations":observations,"raw_failed":raw_failed,"requests":n,"identified":keys.len(),
        "unidentified":unknown,"failed":failed.len(),"error_rate":fraction(failed.len(),n),
        "removed":observations-n,"mixed":mixed,"members":members})
}

fn coverage(rows: &[&Event]) -> Value {
    let mut result = json!({});
    type Dimension = (&'static str, fn(&Event) -> bool);
    let dimensions: [Dimension; 7] = [
        ("time", |e| e.utc.is_some()),
        ("service", |e| valid_id(service(e))),
        ("resource", |e| {
            e.resources.iter().any(|r| !r.key.is_empty())
        }),
        ("request_id", |e| valid_id(&e.request_id)),
        ("trace_id", |e| valid_id(&e.trace_id)),
        ("http", |e| status(e).is_some()),
        ("latency", |e| super::latency(e).is_some()),
    ];
    for (key, has) in dimensions {
        let known = rows.iter().filter(|e| has(e)).count();
        result[key] = json!({"known":known,"pct":fraction(known,rows.len()),
           "missing_example":rows.iter().find(|e|!has(e)).map(|e|e.id)});
    }
    result
}

pub fn diagnose(events: &[Event], cfg: &AnalysisConfig) -> Value {
    let mut scopes: Map<_, Vec<_>> = Map::new();
    for e in events {
        scopes.entry(Scope::of(e)).or_default().push(e);
    }
    let areas: Vec<_> = scopes
        .into_iter()
        .map(|(scope, rows)| {
            let mut area = json!(scope);
            area["events"] = json!(rows.len());
            area["coverage"] = coverage(&rows);
            area["blast"] = blast(&rows);
            area["requests"] = requests(&rows);
            area["incidents"] = incidents(&rows, cfg);
            timing::analyze(&rows, cfg, &mut area);
            area
        })
        .collect();
    json!({"areas":areas,"window_seconds":cfg.window_seconds,"moving_windows":cfg.moving_windows,
        "proximity_seconds":cfg.proximity_seconds,"min_requests":cfg.min_requests,"limit":LIMIT})
}

// Union by size with path compression. Each observation consults the last
// matching signature and typed IDs, avoiding scans over a busy time window.
struct Components {
    parent: Vec<usize>,
    size: Vec<usize>,
}
impl Components {
    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }
    fn join(&mut self, a: usize, b: usize) {
        let (mut a, mut b) = (self.root(a), self.root(b));
        if a == b {
            return;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
    }
}

fn incidents(rows: &[&Event], cfg: &AnalysisConfig) -> Value {
    let mut untimed = 0usize;
    let errors: Vec<_> = rows
        .iter()
        .copied()
        .filter(|e| is_error(e))
        .filter_map(|e| {
            if e.utc.is_none() {
                untimed += 1;
            }
            e.utc.map(|t| (t, e))
        })
        .collect();
    let mut components = Components {
        parent: (0..errors.len()).collect(),
        size: vec![1; errors.len()],
    };
    let gap = Duration::seconds(cfg.proximity_seconds.min(86400) as i64);
    let mut signatures = Map::new();
    let mut ids = Map::new();
    let mut links = vec![];
    for (i, &(at, e)) in errors.iter().enumerate() {
        let mut connect = |prior: Option<usize>, basis: &'static str| {
            if let Some(j) = prior.filter(|&j| at - errors[j].0 <= gap) {
                components.join(i, j);
                links.push((i, j, basis));
            }
        };
        for (field, id) in [("trace_id", &e.trace_id), ("request_id", &e.request_id)] {
            if valid_id(id) {
                connect(ids.insert((field, id), i), field);
            }
        }
        let key = ["ecs_task", "container", "target", "pod", "instance"]
            .iter()
            .find_map(|kind| {
                e.resources
                    .iter()
                    .find(|r| r.kind == *kind && !r.key.is_empty())
            })
            .or_else(|| {
                e.resources.iter().find(|r| {
                    !r.key.is_empty()
                        && r.role == "primary"
                        && !matches!(
                            r.kind.as_str(),
                            "alb" | "nlb" | "api_gateway" | "cloudfront"
                        )
                })
            })
            .map(|r| r.key.as_str());
        // Shared ingress alone would join otherwise unrelated simultaneous failures.
        if valid_id(service(e))
            && (key.is_some()
                || !matches!(
                    e.format.as_str(),
                    "alb" | "nlb" | "cloudfront" | "apigateway"
                ))
        {
            let signature = (
                service(e),
                &e.format,
                key,
                &e.kind,
                &e.error_code,
                e.status,
                &e.endpoint,
                (status(e).is_none() && e.error_code.is_empty())
                    .then(|| super::investigation::template(e)),
            );
            connect(signatures.insert(signature, i), "signature");
        }
    }
    let mut groups: Map<_, Vec<_>> = Map::new();
    for (i, &(_, e)) in errors.iter().enumerate() {
        groups.entry(components.root(i)).or_default().push(e);
    }
    let mut bases: Map<_, Map<_, [u64; 2]>> = Map::new();
    for (i, j, basis) in links {
        bases
            .entry(components.root(i))
            .or_default()
            .entry(basis)
            .or_insert([errors[j].1.id, errors[i].1.id]);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(_, events)| (Reverse(events.len()), events[0].utc, events[0].id));
    let total = groups.len();
    let items: Vec<_> = groups
        .into_iter()
        .take(LIMIT)
        .map(|(root, events)| {
            let services: Set<_> = events
                .iter()
                .map(|e| service(e))
                .filter(|s| valid_id(s))
                .collect();
            let keys: Set<_> = events
                .iter()
                .flat_map(|e| e.resources.iter().map(|r| r.key.as_str()))
                .filter(|s| !s.is_empty())
                .collect();
            let event_ids: Vec<_> = events.iter().map(|e| e.id).collect();
            json!({
                "start":events[0].utc,"end":events.last().unwrap().utc,
                "services":services,"resources":keys,"ids":event_ids,
                "links":bases.remove(&root).unwrap_or_default()
            })
        })
        .collect();
    json!({"untimed":untimed,"total":total,"items":items})
}
