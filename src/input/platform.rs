//! Narrow offline projections. Never retain full WAF headers, SQL dimensions,
//! Kubernetes manifests or Health descriptions in a report.
mod flow;
mod health;
mod kubernetes;
pub(super) use flow::{Flow, is_flow};
pub(crate) use health::correlate_health;

use super::{CHECK, Import, object, tags};
use crate::Event;
use serde_json::{Value, json};

type Result<T> = std::result::Result<T, &'static str>;

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or("")
}
fn required<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    let s = text(v, key);
    if s.is_empty() || s == "-" || s.len() > 2048 || s.chars().any(char::is_control) {
        Err("missing or invalid platform identifier")
    } else {
        Ok(s)
    }
}
fn stamp(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}
fn aws(format: &str, service: &str, resource_type: &str, resource: &str) -> Event {
    let mut e = Event {
        format: format.into(),
        service: service.into(),
        resource_type: resource_type.into(),
        resource: resource.into(),
        ..Default::default()
    };
    tags::insert(&mut e.tags, "cloud", "aws");
    e
}

// Actual JSON objects are inspected a second time when parsing, including
// pretty-printed documents whose complete signature exceeds the sample.
fn signature(v: &Value) -> Option<&'static str> {
    if v.get("webaclId").is_some() && v.get("httpRequest").is_some() {
        Some("waf")
    } else if v.get("MetricList").is_some() && v.get("Identifier").is_some() {
        Some("performance_insights")
    } else if v["source"] == "aws.health"
        || (v.get("eventTypeCode").is_some() && v.get("eventTypeCategory").is_some())
    {
        Some("aws_health")
    } else if v.get("kubernetes").is_some()
        || (v["kind"] == "Event"
            && (v.get("regarding").is_some() || v.get("involvedObject").is_some()))
        || v["kind"] == "EventList"
    {
        Some("kubernetes")
    } else {
        None
    }
}

pub(super) fn probe(sample: &str) -> Option<&'static str> {
    for (key, other, format) in [
        ("webaclId", "httpRequest", "waf"),
        ("MetricList", "Identifier", "performance_insights"),
        ("aws.health", "eventArn", "aws_health"),
        ("eventTypeCode", "eventTypeCategory", "aws_health"),
        ("kind", "involvedObject", "kubernetes"),
        ("kind", "regarding", "kubernetes"),
        ("kubernetes", "pod_name", "kubernetes"),
        ("kubernetes", "namespace_name", "kubernetes"),
    ] {
        if sample.contains(&format!("\"{key}\"")) && sample.contains(&format!("\"{other}\"")) {
            return Some(format);
        }
    }
    None
}

struct Feed<'a, 'b> {
    input: &'a mut Import<'b>,
    line: u64,
}
impl Feed<'_, '_> {
    fn issue(&mut self, msg: &str) {
        self.input.issue(self.line, msg, CHECK);
        self.line += 1
    }
    fn push(&mut self, event: Result<Event>) {
        match event {
            Err(msg) => self.issue(msg),
            Ok(e) => {
                // Preserve distinct scoped subjects when two rows share the
                // same message and timestamp and --dedup is enabled.
                let links = e
                    .resources
                    .iter()
                    .map(|r| json!({"resource":r.id,"role":r.role}))
                    .collect::<Vec<_>>();
                let raw = json!({"timestamp":e.original,"kind":e.kind,"message":e.message,"resource":e.resource,
                    "references":links,"trace_id":e.trace_id,"status":e.status,
                    "request_id":e.request_id,"account":e.account,"region":e.region,"metadata":e.metadata});
                self.input.send(e, self.line, raw.to_string());
                self.line += 1;
            }
        }
    }
    fn pi(&mut self, v: &Value) {
        let id = match required(v, "Identifier") {
            Ok(s) => s,
            Err(msg) => return self.issue(msg),
        };
        let Some(series) = v["MetricList"].as_array().filter(|v| !v.is_empty()) else {
            return self.issue("missing Performance Insights MetricList");
        };
        if !v["NextToken"].is_null() {
            self.issue("incomplete paginated Performance Insights export")
        }
        for s in series {
            let key = &s["Key"];
            let metric = match text(key, "Metric") {
                "db.load.avg" => "DB load average",
                "db.sampledload.avg" => "DB sampled load average",
                _ => {
                    self.issue("unsupported Performance Insights metric");
                    continue;
                }
            };
            let dims = &key["Dimensions"];
            let wait = text(dims, "db.wait_event.name");
            let category = text(dims, "db.wait_event.type");
            if !dims.is_null() && !dims.is_object() {
                self.issue("invalid Performance Insights dimensions");
                continue;
            }
            let grouped = dims.as_object().is_some_and(|d| !d.is_empty());
            if grouped && wait.is_empty() && category.is_empty() {
                self.issue("expected DB load total or wait event dimensions");
                continue;
            }
            let Some(points) = s["DataPoints"].as_array().filter(|v| !v.is_empty()) else {
                self.issue("missing Performance Insights DataPoints");
                continue;
            };
            for p in points {
                let Some(value) = p["Value"].as_f64().filter(|n| n.is_finite() && *n >= 0.) else {
                    self.issue("invalid DB load value");
                    continue;
                };
                let mut e = aws("performance_insights", "RDS", "rds", id);
                e.original = stamp(&p["Timestamp"]);
                e.kind = "metric".into();
                e.account = text(v, "account").into();
                e.region = text(v, "region").into();
                let label = if !wait.is_empty() {
                    wait
                } else if !category.is_empty() {
                    category
                } else {
                    "total"
                };
                e.message = format!("{metric} · {label} = {value} AAS");
                e.metadata = json!({"metric":metric,"value":value,"unit":"AAS",
                    "labels":{"resource":id,"wait_event":wait,"wait_type":category},
                    "series":if grouped{"wait"}else{"total"}});
                self.push(Ok(e));
            }
        }
    }
}

pub(super) fn import(input: &mut Import<'_>, v: &Value, line: u64, format: &str) -> bool {
    let forced = !matches!(input.options.format.as_str(), "" | "auto");
    let platform = matches!(
        format,
        "waf" | "performance_insights" | "aws_health" | "kubernetes"
    );
    if forced && !platform {
        return false;
    }
    let rows = if let Some(rows) = v.as_array() {
        rows.as_slice()
    } else if matches!(text(v, "kind"), "EventList" | "List") && v["items"].is_array() {
        v["items"].as_array().unwrap().as_slice()
    } else if let Some(rows) = v["events"].as_array() {
        rows.as_slice()
    } else {
        std::slice::from_ref(v)
    };
    if !platform && !rows.iter().any(|row| signature(row).is_some()) {
        return false;
    }
    let mut feed = Feed { input, line };
    if rows.is_empty() {
        feed.issue("empty platform record list")
    }
    for row in rows {
        let source = if forced {
            format
        } else {
            signature(row).unwrap_or(format)
        };
        match source {
            "waf" => feed.push(waf(row)),
            "performance_insights" => feed.pi(row),
            "kubernetes" => feed.push(kubernetes::event(row, v)),
            "aws_health" => feed.push(health::event(row)),
            _ => {
                feed.input.value(row, v, format, feed.line, None);
                feed.line += 1
            }
        }
    }
    true
}

fn waf(v: &Value) -> Result<Event> {
    let acl = required(v, "webaclId")?;
    let req = &v["httpRequest"];
    if !req.is_object() {
        return Err("missing WAF httpRequest");
    }
    let action = required(v, "action")?;
    let (kind, severity) = match action {
        "ALLOW" => ("waf_allow", "info"),
        "BLOCK" => ("waf_block", "warn"),
        "CAPTCHA" => ("waf_captcha", "warn"),
        "CHALLENGE" => ("waf_challenge", "warn"),
        _ => return Err("unknown WAF terminating action"),
    };
    let mut e = aws("waf", "WAF", "waf_acl", acl);
    e.original = stamp(&v["timestamp"]);
    e.kind = kind.into();
    e.severity = severity.into();
    e.request_id = text(req, "requestId").into();
    e.endpoint = object::endpoint(text(req, "uri"));
    let method = text(req, "httpMethod");
    e.message = format!("WAF {action} {method} {}", e.endpoint);
    if acl.starts_with("arn:") {
        let parts: Vec<_> = acl.splitn(6, ':').collect();
        if parts.len() != 6 || !matches!(parts[2], "wafv2" | "waf" | "waf-regional") {
            return Err("invalid WAF ACL ARN");
        }
        e.account = parts[4].into();
        if !parts[5].starts_with("global/") {
            e.region = parts[3].into();
        }
    }
    let rule = text(v, "terminatingRuleId");
    if !rule.is_empty() && rule != "Default_Action" {
        e.reference(
            "waf_rule",
            &format!("{acl}/{rule}"),
            "terminating",
            "observed",
        );
    }
    let source = text(v, "httpSourceName");
    let src = text(v, "httpSourceId");
    if !src.is_empty() && src != "-" {
        let (kind, id) = match source {
            "ALB" => (
                "alb",
                src.split_once("-app/")
                    .filter(|(account, _)| *account == e.account)
                    .map_or_else(|| src.to_owned(), |(_, path)| format!("app/{path}")),
            ),
            "CF" => ("cloudfront", src.into()),
            _ => ("waf_source", format!("{source}/{src}")),
        };
        e.reference(kind, &id, "protected", "observed");
    }
    e.metadata = json!({"action":action,"method":method,"source":source,
        "rule_type":text(v,"terminatingRuleType"),"response_code":v["responseCodeSent"].as_u64()});
    Ok(e)
}
