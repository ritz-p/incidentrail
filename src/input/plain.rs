use super::object::{endpoint, trace_id};
use crate::Event;
use regex::Regex;
use std::sync::LazyLock;

static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
    r"^\[?(?P<timestamp>(?:",
    r"\d{4}[-/]\d\d[-/]\d\d[T ]\d\d:\d\d:\d\d|\d{8}T\d{6}|\d{1,2}/[A-Za-z]{3}/\d{4}:\d\d:\d\d:\d\d",
    r")(?:[.,]\d+)?(?: ?(?:Z|UTC|JST|[+-]\d\d:?\d\d))?|-?\d{1,19}(?:\.\d+)?)\]?(?:\s+|$)"
)).unwrap()
});
static ACCESS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\S+\s+\S+\s+\S+\s+\[([^\]]+)\]\s+"([^"]*)"\s+(\d{3})\s+"#).unwrap()
});
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:\\.|[^"\\])*"|[^\s"]+"#).unwrap());
static KV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(request[_-]?id|trace[_-]?id|service|status|latency_ms|task_id|container_id|deployment_id|resource|error_code)[=:]\s*([^\s,]+)").unwrap()
});

pub(super) fn is_alb(s: &str) -> bool {
    matches!(
        s.split_ascii_whitespace().next(),
        Some("http" | "https" | "h2" | "grpcs" | "ws" | "wss")
    )
}

pub(super) fn is_access(s: &str) -> bool {
    ACCESS.is_match(s)
}
pub(super) fn has_prefix(s: &str) -> bool {
    PREFIX.is_match(s)
}

fn alb(s: &str) -> Result<Event, &'static str> {
    let tokens: Vec<_> = TOKEN
        .find_iter(s)
        .take(25)
        .map(|m| m.as_str().trim_matches('"'))
        .collect();
    if tokens.len() < 13 || !is_alb(s) {
        return Err("incomplete ALB record");
    }
    let status = tokens[8]
        .parse::<u16>()
        .ok()
        .filter(|n| (100..600).contains(n))
        .ok_or("invalid ALB status")?;
    let mut event = Event {
        format: "alb".into(),
        original: tokens[1].into(),
        resource: tokens[2].into(),
        resource_type: "AWS::ElasticLoadBalancingV2::LoadBalancer".into(),
        status: Some(status),
        endpoint: endpoint(tokens[12]),
        message: format!("HTTP {status} {}", tokens[12]),
        latency_ms: tokens[6]
            .parse::<f64>()
            .ok()
            .map(|s| s * 1000.0)
            .filter(|n| n.is_finite() && *n >= 0.0),
        metadata: serde_json::json!({"target":tokens[4],"target_status":tokens[9]}),
        ..Default::default()
    };
    event.reference("target", tokens[4], "destination", "observed");
    if let Some(group) = tokens.get(16).filter(|s| s.starts_with("arn:")) {
        event.reference("target_group", group, "route", "observed");
        let mut parts = group.split(':').skip(3);
        event.region = parts.next().unwrap_or_default().into();
        event.account = parts.next().unwrap_or_default().into();
    }
    if let Some(trace) = tokens.get(17).filter(|t| **t != "-") {
        event.trace_id = trace_id(trace)
    }
    if let Some(code) = tokens.get(24).filter(|t| **t != "-") {
        event.error_code = (*code).into()
    }
    Ok(event)
}

pub(super) fn event(s: &str, format: &str) -> Result<Event, &'static str> {
    if format == "alb" {
        return alb(s);
    }
    if format == "access" {
        let m = ACCESS
            .captures(s)
            .ok_or("invalid Common or Combined Log Format")?;
        return Ok(Event {
            format: format.into(),
            original: m[1].into(),
            endpoint: endpoint(&m[2]),
            status: m[3].parse().ok(),
            message: format!("HTTP {} {}", &m[3], &m[2]),
            ..Default::default()
        });
    }
    let (stamp, msg) = PREFIX.captures(s).map_or(("", s), |m| {
        (
            m.name("timestamp").unwrap().as_str(),
            &s[m.get(0).unwrap().end()..],
        )
    });
    let mut e = Event {
        format: format.into(),
        original: stamp.into(),
        message: msg.into(),
        manual: format == "manual",
        ..Default::default()
    };
    for token in msg.split_ascii_whitespace() {
        if let Some((k, v)) = token.split_once('=') {
            super::tags::insert(&mut e.tags, k, v.trim_end_matches(','))
        }
    }
    for kv in KV.captures_iter(msg) {
        let value = &kv[2];
        match kv[1].to_ascii_lowercase().as_str() {
            "service" => e.service = value.into(),
            "status" => e.status = value.parse().ok().filter(|n| (100..=599).contains(n)),
            "latency_ms" => {
                e.latency_ms = value
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
            }
            "task_id" => e.task_id = value.into(),
            "deployment_id" => e.deployment_id = value.into(),
            "container_id" => e.container_id = value.into(),
            "resource" => e.resource = value.into(),
            "error_code" => e.error_code = value.into(),
            key if key.starts_with("trace") => e.trace_id = trace_id(value),
            _ => e.request_id = value.into(),
        }
    }
    Ok(e)
}

pub(super) fn continuation(s: &str) -> bool {
    s.starts_with([' ', '\t'])
        || s.starts_with("Caused by:")
        || s.starts_with("Traceback (")
        || s.starts_with("... ")
}
