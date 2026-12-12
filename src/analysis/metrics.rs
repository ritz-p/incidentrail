use super::{AnalysisConfig, classify::is_error, fraction, latency, status};
use crate::Event;
use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_BUCKETS: i64 = 1440;
const MAX_ANOMALIES: usize = 256;

#[derive(Default)]
struct Bucket<'a> {
    events: usize,
    requests: usize,
    failed: usize,
    errors: usize,
    health: usize,
    starts: usize,
    sum: f64,
    samples: usize,
    codes: BTreeMap<u16, usize>,
    types: BTreeMap<&'a str, (usize, u64)>,
    resources: BTreeMap<&'a str, (usize, u64)>,
    first: Option<u64>,
    last: Option<u64>,
    bad: Option<u64>,
    slow: Option<u64>,
    slowest: f64,
    unhealthy: Option<u64>,
    task: Option<u64>,
}

impl<'a> Bucket<'a> {
    fn push(&mut self, e: &'a Event) {
        self.events += 1;
        self.first.get_or_insert(e.id);
        self.last = Some(e.id);
        if let Some(code) = status(e) {
            self.requests += 1;
            *self.codes.entry(code).or_default() += 1;
            if code >= 400 {
                self.failed += 1;
                self.bad.get_or_insert(e.id);
            }
        }
        if let Some(x) = latency(e) {
            self.samples += 1;
            self.sum += x;
            if x >= self.slowest {
                self.slowest = x;
                self.slow = Some(e.id);
            }
        }
        if is_error(e) {
            self.errors += 1;
            self.types.entry(error_label(e)).or_insert((0, e.id)).0 += 1;
            if !e.resource.is_empty() {
                self.resources.entry(&e.resource).or_insert((0, e.id)).0 += 1;
            }
        }
        if e.kind == "health_failed" {
            self.health += 1;
            self.unhealthy.get_or_insert(e.id);
        }
        if e.kind == "resource_start" {
            self.starts += 1;
            self.task.get_or_insert(e.id);
        }
    }
    fn mean(&self) -> Option<f64> {
        (self.samples > 0).then(|| self.sum / self.samples as f64)
    }
}

pub fn error_label(e: &Event) -> &str {
    if !e.error_code.is_empty() {
        &e.error_code
    } else if !e.kind.is_empty() {
        &e.kind
    } else {
        "other"
    }
}

fn date(t: i64) -> Option<String> {
    DateTime::<Utc>::from_timestamp(t, 0).map(|x| x.to_rfc3339_opts(SecondsFormat::Secs, true))
}

pub fn series(events: &[Event], cfg: &AnalysisConfig) -> Value {
    let mut times = events.iter().filter_map(|e| e.utc);
    let Some(first) = times.next() else {
        return json!({"series":[],"anomalies":[],"bucket_seconds":null,"anomalies_truncated":false});
    };
    let last = times.next_back().unwrap_or(first);
    let seconds = (last.timestamp() - first.timestamp()).max(0) + 1;
    let width = 1 + (seconds - 1) / MAX_BUCKETS;
    let left = first.timestamp().div_euclid(width) * width;
    let n = ((last.timestamp() - left) / width + 1) as usize;
    let mut buckets: Vec<Bucket> = (0..n).map(|_| Bucket::default()).collect();
    for e in events {
        if let Some(t) = e.utc {
            buckets[((t.timestamp() - left) / width) as usize].push(e);
        }
    }
    let mut series = Vec::with_capacity(n);
    let mut anomalies = Vec::new();
    let mut truncated = false;
    let mut seen = BTreeSet::new();
    let k = cfg.moving_windows.clamp(2, 60);
    let mut prev = None;
    let mut gap = 0;
    for (i, b) in buckets.iter().enumerate() {
        let from = date(left + i as i64 * width);
        let to = date(left + (i as i64 + 1) * width);
        let rate = fraction(b.failed, b.requests);
        series.push(json!({"from":from,"requests":b.requests,"failed":b.failed,"errors":b.errors,
            "error_rate":rate,"rps":b.requests as f64/width as f64,"latency_ms":b.mean(),"statuses":b.codes}));
        let mut flag_for = |reason: &str,
                            value: f64,
                            threshold: f64,
                            id: Option<u64>,
                            begin: &Option<String>,
                            stop: &Option<String>| {
            if anomalies.len() >= MAX_ANOMALIES {
                truncated = true;
                return;
            }
            let ids: Vec<_> = id
                .into_iter()
                .chain(b.first.filter(|x| Some(*x) != id))
                .collect();
            anomalies.push(
                json!({"reason":reason,"value":value,"threshold":threshold,"from":begin,"to":stop,
                "estimated":true,"ids":ids}),
            );
        };
        if b.events == 0 {
            gap += 1;
        } else {
            if gap >= k {
                let gap_start = date(left + (i - gap) as i64 * width);
                flag_for(
                    "empty buckets before next log",
                    gap as f64,
                    k as f64,
                    prev,
                    &gap_start,
                    &from,
                );
            }
            gap = 0;
            prev = b.last;
        }
        let mut flag = |reason: &str, value: f64, threshold: f64, id: Option<u64>| {
            flag_for(reason, value, threshold, id, &from, &to)
        };
        if b.requests >= cfg.min_requests && rate.is_some_and(|x| x >= cfg.error_threshold_pct) {
            flag(
                "high HTTP error rate (%)",
                rate.unwrap_or_default(),
                cfg.error_threshold_pct,
                b.bad,
            );
        }
        if b.samples >= cfg.min_requests && b.mean().is_some_and(|x| x > cfg.latency_limit_ms) {
            flag(
                "high mean latency (ms)",
                b.mean().unwrap_or_default(),
                cfg.latency_limit_ms,
                b.slow,
            );
        }
        for (kind, &(count, id)) in &b.types {
            if seen.insert(*kind) && i >= k {
                flag("first observed error type", 1.0, 1.0, Some(id));
            }
            if count >= cfg.min_requests {
                flag(
                    "repeated error type",
                    count as f64,
                    cfg.min_requests as f64,
                    Some(id),
                );
            }
        }
        if b.errors >= cfg.min_requests {
            if let Some(&(count, id)) = b.resources.values().max_by_key(|x| x.0) {
                let pct = 100.0 * count as f64 / b.errors as f64;
                if pct >= 80.0 {
                    flag(
                        "errors concentrated on one resource (%)",
                        pct,
                        80.0,
                        Some(id),
                    );
                }
            }
        }
        if i < k {
            continue;
        }
        let base = &buckets[i - k..i];
        let avg =
            |select: fn(&Bucket) -> usize| base.iter().map(select).sum::<usize>() as f64 / k as f64;
        let traffic = avg(|w| w.requests);
        let current = b.requests as f64;
        if traffic >= cfg.min_requests as f64 {
            if current >= 2.0 * traffic {
                flag(
                    "traffic above moving average",
                    current,
                    2.0 * traffic,
                    b.first,
                );
            }
            if current <= 0.5 * traffic && i + 1 < n {
                flag(
                    "traffic below moving average",
                    current,
                    0.5 * traffic,
                    base[k - 1].last.or(prev),
                );
            }
            if b.requests >= cfg.min_requests {
                let threshold = 100.0 * avg(|w| w.failed) / traffic + 5.0;
                if let Some(value) = rate.filter(|x| *x >= threshold) {
                    flag(
                        "HTTP error rate above rolling baseline (%)",
                        value,
                        threshold,
                        b.bad,
                    );
                }
            }
        }
        for (name, count, mean, id) in [
            (
                "health failures above moving average",
                b.health,
                avg(|w| w.health),
                b.unhealthy,
            ),
            (
                "resource starts above moving average",
                b.starts,
                avg(|w| w.starts),
                b.task,
            ),
        ] {
            let threshold = (2.0 * mean).max(3.0);
            if count as f64 >= threshold {
                flag(name, count as f64, threshold, id);
            }
        }
        if b.samples >= cfg.min_requests && avg(|w| w.samples) >= cfg.min_requests as f64 {
            let threshold =
                2.0 * base.iter().map(|w| w.sum).sum::<f64>() / (avg(|w| w.samples) * k as f64);
            if let Some(value) = b.mean().filter(|x| *x > threshold) {
                flag(
                    "latency above rolling baseline (ms)",
                    value,
                    threshold,
                    b.slow,
                );
            }
        }
    }
    json!({"bucket_seconds":width,"series":series,"anomalies":anomalies,"anomalies_truncated":truncated})
}
