//! Deterministic statistics over normalized observations in chronological order.
mod classify;
mod context;
mod diagnosis;
mod investigation;
mod metrics;
mod resources;
mod scopes;
mod traces;
mod versions;
pub use classify::{classify, is_change, is_error};
pub use context::links;

use crate::Event;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AnalysisConfig {
    pub slo_type: String,
    pub target_pct: f64,
    pub latency_limit_ms: f64,
    pub period_requests: Option<u64>,
    pub period_seconds: Option<u64>,
    pub error_threshold_pct: f64,
    pub min_requests: usize,
    pub proximity_seconds: u64,
    pub window_seconds: u64,
    pub moving_windows: usize,
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            slo_type: "requests".into(),
            target_pct: 99.9,
            latency_limit_ms: 500.0,
            period_requests: None,
            period_seconds: None,
            error_threshold_pct: 5.0,
            min_requests: 5,
            proximity_seconds: 60,
            window_seconds: 300,
            moving_windows: 5,
        }
    }
}

impl AnalysisConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.slo_type.as_str(), "requests" | "latency" | "time") {
            return Err("slo_type must be requests, latency or time".into());
        }
        if !(self.target_pct > 0.0 && self.target_pct < 100.0)
            || !(self.error_threshold_pct > 0.0 && self.error_threshold_pct <= 100.0)
        {
            return Err("target_pct must be in (0,100) and error_threshold_pct in (0,100]".into());
        }
        if !(self.latency_limit_ms > 0.0 && self.latency_limit_ms.is_finite())
            || self.min_requests == 0
            || !(2..=60).contains(&self.moving_windows)
        {
            return Err(
                "expected a positive latency_limit_ms and min_requests, moving_windows in 2..60"
                    .into(),
            );
        }
        if self.proximity_seconds > 86400
            || !(1..=86400).contains(&self.window_seconds)
            || self.period_seconds == Some(0)
            || self.period_requests == Some(0)
        {
            return Err(
                "window_seconds must be 1..86400, proximity_seconds 0..86400 and periods positive"
                    .into(),
            );
        }
        Ok(())
    }
}

fn fraction(n: usize, total: usize) -> Option<f64> {
    (total > 0).then(|| 100.0 * n as f64 / total as f64)
}
fn status(e: &Event) -> Option<u16> {
    e.status.filter(|s| (100..=599).contains(s))
}
fn latency(e: &Event) -> Option<f64> {
    e.latency_ms.filter(|x| x.is_finite() && *x >= 0.0)
}

fn latency_stats(sorted: &[f64]) -> Value {
    let n = sorted.len();
    let rank = |p: usize| (n > 0).then(|| sorted[(p * n).div_ceil(100) - 1]);
    let mean = (n > 0).then(|| sorted.iter().sum::<f64>() / n as f64);
    json!({"samples":n,"mean":mean,"max":sorted.last(),"p50":rank(50),"p90":rank(90),"p95":rank(95),"p99":rank(99)})
}

fn slo(
    cfg: &AnalysisConfig,
    requests: usize,
    failed: usize,
    sorted: &[f64],
    incident: &Value,
) -> Value {
    let time = cfg.slo_type == "time";
    let (total, bad, period) = match cfg.slo_type.as_str() {
        "time" => (
            incident["coverage_ms"].as_f64().map(|x| x / 1000.0),
            incident["duration_ms"].as_f64().map(|x| x / 1000.0),
            cfg.period_seconds,
        ),
        "latency" => (
            Some(sorted.len() as f64),
            Some((sorted.len() - sorted.partition_point(|x| *x <= cfg.latency_limit_ms)) as f64),
            cfg.period_requests,
        ),
        _ => (
            Some(requests as f64),
            Some(failed as f64),
            cfg.period_requests,
        ),
    };
    let allowance = (100.0 - cfg.target_pct) / 100.0;
    let budget_total = period
        .map(|x| x as f64)
        .or(total)
        .filter(|x| *x > 0.0 && total.is_none_or(|n| *x >= n));
    let budget = budget_total.map(|n| n * allowance);
    let ratio = bad.zip(total).filter(|(_, n)| *n > 0.0).map(|(b, n)| b / n);
    let consumed = bad
        .zip(budget)
        .filter(|_| ratio.is_some())
        .map(|(b, n)| 100.0 * b / n);
    json!({
        "type":cfg.slo_type,"unit":if time {"seconds"} else {"requests"},
        "target_pct":cfg.target_pct,"latency_limit_ms":cfg.latency_limit_ms,
        "assumed":time||period.is_some(),"estimated_duration":time,
        "observed":total,"period":budget_total,"bad":bad,"sli_pct":ratio.map(|x|100.0*(1.0-x)),
        "budget":budget,"consumed_pct":consumed,"remaining":budget.zip(bad).filter(|_|ratio.is_some()).map(|(n,b)|n-b),
        "burn_rate":ratio.map(|x|x/allowance),"repeat_consumed_pct":consumed.map(|x|2.0*x),
        "period_too_short":period.is_some() && budget_total.is_none()
    })
}

/// Input must already be filtered, masked as appropriate, and sorted by UTC (unknowns last).
/// Unavailable estimates and ratios with no observations are JSON null.
pub fn analyze(events: &[Event], cfg: &AnalysisConfig) -> Value {
    let mut services = BTreeMap::new();
    let mut resources = BTreeMap::new();
    let mut endpoints = BTreeMap::new();
    let mut types = BTreeMap::new();
    let mut codes = BTreeMap::new();
    let mut latencies = Vec::new();
    let (mut requests, mut failed, mut errors) = (0, 0, 0);
    for e in events {
        if let Some(x) = latency(e) {
            latencies.push(x);
        }
        if let Some(s) = status(e) {
            requests += 1;
            *codes.entry(s).or_insert(0usize) += 1;
            if s >= 400 {
                failed += 1;
            }
        }
        if classify::is_error(e) {
            errors += 1;
            for (map, key) in [
                (&mut services, &e.service),
                (&mut resources, &e.resource),
                (&mut endpoints, &e.endpoint),
            ] {
                if !key.is_empty() {
                    *map.entry(key).or_insert(0usize) += 1;
                }
            }
            *types.entry(metrics::error_label(e)).or_insert(0usize) += 1;
        }
    }
    latencies.sort_unstable_by(f64::total_cmp);
    let mut ranked: Vec<_> = types.into_iter().collect();
    ranked.sort_by_key(|x| std::cmp::Reverse(x.1));
    let (links, truncated) = context::links(events, cfg);
    let incident = context::Observations::new(events).analyze(cfg);
    let mut report = json!({
        "resource_stats":resources::summarize(events,cfg),
        "traces":traces::traces(events),
        "scopes":scopes::summarize(events),
        "versions":versions::versions(events,cfg),
        "diagnosis":diagnosis::diagnose(events,cfg),
    "investigation":investigation::investigate(events,cfg),
        "resource_thresholds":{"min_requests":cfg.min_requests,"error_threshold_pct":cfg.error_threshold_pct,"latency_limit_ms":cfg.latency_limit_ms},
        "requests":requests,"success":requests-failed,"failed":failed,
        "error_rate":fraction(failed,requests),"statuses":codes,"errors":errors,
        "errors_by_service":services,"errors_by_resource":resources,"errors_by_endpoint":endpoints,
        "error_ranking":ranked,"latency":latency_stats(&latencies),"links":links,
        "links_truncated":truncated,"slo":slo(cfg,requests,failed,&latencies,&incident)
    });
    for mut part in [incident, metrics::series(events, cfg)] {
        if let (Some(dst), Value::Object(src)) = (report.as_object_mut(), &mut part) {
            dst.append(src);
        }
    }
    report
}
