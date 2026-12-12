use super::{
    AnalysisConfig,
    classify::{is_change, is_error},
    fraction, status,
};
use crate::Event;
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use std::collections::HashMap;

const MAX_LINKS: usize = 10_000;
const MAX_CHANGES: usize = 512;

fn known(s: &str) -> bool {
    !matches!(
        s.trim(),
        "" | "-" | "?" | "null" | "None" | "unknown" | "n/a" | "N/A"
    )
}

// Consecutive occurrences form a chain instead of generating all pairs.
// Never merge request IDs with trace IDs from a different namespace.
pub fn links(events: &[Event], cfg: &AnalysisConfig) -> (Vec<Value>, bool) {
    let mut index = HashMap::new();
    let mut service_changes: HashMap<_, &Event> = HashMap::new();
    let mut links = Vec::new();
    let mut previous: Option<&Event> = None;
    for e in events {
        let scope = super::traces::scope(e);
        let mut linked = Vec::new();
        let mut add = |a: &Event, kind: &str, reason: &str| {
            if linked.contains(&a.id) || e.id == a.id {
                return;
            }
            if links.len() <= MAX_LINKS {
                links.push(json!({"a":a.id,"b":e.id,"kind":kind,"reason":reason}));
            }
            linked.push(a.id);
        };
        for (label, key) in [
            ("request_id", e.request_id.as_str()),
            ("trace_id", &e.trace_id),
            ("deployment_id", &e.deployment_id),
            ("task_id", &e.task_id),
            ("container_id", &e.container_id),
        ] {
            if super::traces::valid_id(key) {
                if let Some(a) = index.insert((label, key, scope), e) {
                    add(a, "confirmed", label);
                }
            }
        }
        if known(&e.resource) {
            let key = e.resource.as_str();
            if let Some(a) = index.insert(("resource", key, scope), e) {
                if key.starts_with("arn:") || key.starts_with("ARN_") {
                    add(a, "confirmed", "resource ARN");
                } else if (a.service.as_str(), &a.account, &a.region)
                    == (e.service.as_str(), &e.account, &e.region)
                    && (is_error(a) || is_error(e) || is_change(a) || is_change(e))
                    && close(a, e, cfg)
                {
                    add(
                        a,
                        "inferred",
                        "same resource name, service, region and account fields",
                    );
                }
            }
        }
        if known(&e.service) {
            if is_error(e) {
                if let Some(a) = service_changes.get(&(e.service.as_str(), scope)) {
                    if close(a, e, cfg) {
                        add(a, "inferred", "change then error on same service");
                    }
                }
            }
            if is_change(e) {
                service_changes.insert((e.service.as_str(), scope), e);
            }
        }
        if let Some(a) = previous {
            if super::traces::scope(a) == scope
                && a.service != e.service
                && (is_change(a) || is_change(e) || is_error(a) || is_error(e))
                && close(a, e, cfg)
            {
                add(a, "temporal", "adjacent observations only");
            }
        }
        if links.len() > MAX_LINKS {
            links.truncate(MAX_LINKS);
            return (links, true);
        }
        previous = Some(e);
    }
    (links, false)
}

fn close(a: &Event, b: &Event, cfg: &AnalysisConfig) -> bool {
    a.utc.zip(b.utc).is_some_and(|(x, y)| {
        x <= y && y - x <= chrono::Duration::seconds(cfg.proximity_seconds.min(86400) as i64)
    })
}

pub(super) struct Observations<'a> {
    timed: Vec<(DateTime<Utc>, &'a Event)>,
    prefix: Vec<(usize, usize)>,
}

impl<'a> Observations<'a> {
    pub fn new(events: &'a [Event]) -> Self {
        let mut timed = Vec::new();
        let mut prefix = vec![(0, 0)];
        let (mut total, mut bad) = (0, 0);
        for e in events {
            if let Some(t) = e.utc {
                timed.push((t, e));
                if let Some(s) = status(e) {
                    total += 1;
                    bad += usize::from(s >= 400);
                }
                prefix.push((total, bad));
            }
        }
        Self { timed, prefix }
    }

    fn before(&self, t: DateTime<Utc>) -> usize {
        self.timed.partition_point(|(x, _)| *x < t)
    }

    fn range(&self, a: usize, b: usize) -> Value {
        let requests = self.prefix[b].0 - self.prefix[a].0;
        let failed = self.prefix[b].1 - self.prefix[a].1;
        json!({"requests":requests,"failed":failed,"error_rate":fraction(failed,requests)})
    }

    pub fn analyze(&self, cfg: &AnalysisConfig) -> Value {
        let span = chrono::Duration::seconds(cfg.window_seconds.min(86400) as i64);
        let mut changes = Vec::new();
        let mut change_count = 0;
        let mut last_bad = None;
        let mut first_bad = None;
        let mut failure_count = 0;
        let mut markers = serde_json::Map::new();
        for (t, e) in &self.timed {
            if is_change(e) {
                change_count += 1;
                if changes.len() < MAX_CHANGES {
                    let left = t.checked_sub_signed(span).map_or(0, |x| self.before(x));
                    let mid = self.before(*t);
                    let right = t
                        .checked_add_signed(span)
                        .map_or(self.timed.len(), |x| self.before(x));
                    changes.push(json!({"id":e.id,"at":t,"before":self.range(left,mid),"after":self.range(mid,right)}));
                }
            }
            // A 4xx response alone is not evidence of service unavailability.
            if is_error(e) && !matches!(e.status, Some(400..=499)) {
                first_bad.get_or_insert((*t, e.id));
                last_bad = Some(*t);
                failure_count += 1;
            }
        }
        let first = |kind: &str, after: Option<DateTime<Utc>>| {
            self.timed
                .iter()
                .find(|(t, e)| e.kind == kind && after.is_none_or(|x| *t >= x))
                .map(|(t, e)| (*t, e.id))
        };
        let confirmed = first("recovery_confirmed", last_bad);
        let resolved = first("alert_resolved", last_bad);
        let healthy = first("health_recovered", last_bad);
        let detected = first("alert", None);
        let recognized = first("recognition", None);
        let response = first("response_start", None);
        let supported = failure_count >= 2
            || confirmed.is_some()
            || detected.is_some()
            || recognized.is_some()
            || resolved.is_some()
            || healthy.is_some();
        let mut mark = |key: &str, v: Option<(DateTime<Utc>, u64)>| {
            if let Some((_, id)) = v {
                markers.insert(key.to_string(), json!(id));
            }
            v.map(|x| x.0)
        };
        let start = mark("start", first_bad.filter(|_| supported));
        let end = mark(
            "end",
            [confirmed, resolved, healthy]
                .into_iter()
                .flatten()
                .min()
                .filter(|_| start.is_some()),
        );
        let detected = mark("detected", detected);
        let recognized = mark("recognized", recognized);
        let response = mark("response_started", response);
        let confirmed = mark("recovery_confirmed", confirmed);
        let elapsed = |stop: Option<DateTime<Utc>>| {
            start
                .zip(stop)
                .filter(|(a, b)| a <= b)
                .map(|(a, b)| (b - a).num_milliseconds())
        };
        let baseline = start.map(|t| self.range(0, self.before(t)));
        let during = start.map(|t| {
            self.range(
                self.before(t),
                end.map_or(self.timed.len(), |x| {
                    self.timed.partition_point(|(s, _)| *s <= x)
                }),
            )
        });
        let coverage_ms = self
            .timed
            .first()
            .zip(self.timed.last())
            .map(|(a, b)| (b.0 - a.0).num_milliseconds());
        json!({
            "start":start,"end":end,"duration_ms":elapsed(end),"estimated":true,"coverage_ms":coverage_ms,
            "detected":detected,"recognized":recognized,"response_started":response,"recovery_confirmed":confirmed,
            "detection_ms":elapsed(detected),"recognition_ms":elapsed(recognized),"response_ms":elapsed(response),
            "confirmation_ms":elapsed(confirmed),"evidence":markers,"baseline":baseline,"during":during,
            "changes":changes,"changes_total":change_count,"window_seconds":cfg.window_seconds,
        })
    }
}
