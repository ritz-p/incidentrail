//! Offline JSON adapters. Emit individual measurements, never count them as requests.
use super::{CHECK, Import, tags};
use crate::Event;
use serde_json::{Value, json};

pub(super) fn signature(v: &Value) -> Option<&'static str> {
    if ["resourceLogs", "resourceSpans", "resourceMetrics"]
        .iter()
        .any(|k| v.get(k).is_some())
    {
        Some("otlp")
    } else if v.get("MetricDataResults").is_some() || v.get("Datapoints").is_some() {
        Some("cloudwatch_metrics")
    } else if v.pointer("/data/resultType").is_some() && v.pointer("/data/result").is_some() {
        Some("prometheus")
    } else {
        None
    }
}
pub(super) fn probe(s: &str) -> Option<&'static str> {
    if [
        "\"resourceLogs\"",
        "\"resourceSpans\"",
        "\"resourceMetrics\"",
    ]
    .iter()
    .any(|v| s.contains(v))
    {
        Some("otlp")
    } else if s.contains("\"MetricDataResults\"") || s.contains("\"Datapoints\"") {
        Some("cloudwatch_metrics")
    } else if s.contains("\"resultType\"") && s.contains("\"result\"") {
        Some("prometheus")
    } else {
        None
    }
}
fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(_) | Value::Bool(_) => v.to_string(),
        _ => String::new(),
    }
}
fn attrs(v: &Value) -> Value {
    items(v)
        .iter()
        .filter_map(|a| {
            let name = a["key"].as_str()?;
            let value = ["stringValue", "intValue", "doubleValue", "boolValue"]
                .iter()
                .find_map(|k| a["value"].get(k))?;
            Some((name, value.clone()))
        })
        .collect()
}
fn pick(v: &Value, keys: &[&str]) -> String {
    keys.iter()
        .map(|k| text(&v[k]))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}
fn base(format: &str, labels: &Value) -> Event {
    let mut e = Event {
        format: format.into(),
        service: pick(labels, &["service.name", "service", "job"]),
        region: pick(labels, &["cloud.region", "region"]),
        account: pick(labels, &["cloud.account.id", "account"]),
        resource: pick(labels, &["service.instance.id", "instance", "host.id"]),
        ..Default::default()
    };
    tags::extract(&mut e, labels);
    e
}
struct Feed<'a, 'i> {
    input: &'a mut Import<'i>,
    line: u64,
}
impl Feed<'_, '_> {
    fn reject(&mut self, why: &str) {
        self.input.issue(self.line, why, CHECK);
        self.line += 1
    }
    fn push(&mut self, e: Event, raw: &Value) {
        self.input.send(e, self.line, raw.to_string());
        self.line += 1;
    }
    fn metric(
        &mut self,
        format: &str,
        name: &str,
        unit: &str,
        labels: &Value,
        time: &Value,
        value: &Value,
    ) {
        let Ok(number) = text(value).parse::<f64>() else {
            return self.reject("invalid metric value");
        };
        if !number.is_finite() || name.is_empty() || text(time).is_empty() {
            return self.reject("missing metric identity, timestamp or finite value");
        }
        let mut e = base(format, labels);
        e.original = text(time);
        e.kind = "metric".into();
        e.message = format!("{name} = {number} {unit}");
        e.metadata = json!({"metric":name,"unit":unit,"value":number,"labels":labels});
        let raw = json!({"timestamp":time,"measurement":e.metadata});
        self.push(e, &raw)
    }
    fn prometheus(&mut self, root: &Value) {
        let data = &root["data"];
        if !matches!(data["resultType"].as_str(), Some("matrix" | "vector")) {
            return self.reject("expected Prometheus matrix or vector");
        }
        for series in items(&data["result"]) {
            let labels = &series["metric"];
            let name = labels["__name__"].as_str().unwrap_or("query");
            let points = series
                .get("value")
                .map(std::slice::from_ref)
                .unwrap_or_else(|| items(&series["values"]));
            if points.is_empty() {
                self.reject("missing Prometheus samples")
            }
            for p in points {
                self.metric("prometheus", name, "", labels, &p[0], &p[1])
            }
        }
    }
    fn cloudwatch(&mut self, root: &Value) {
        for s in items(&root["MetricDataResults"]) {
            let times = items(&s["Timestamps"]);
            let values = items(&s["Values"]);
            if times.is_empty() || times.len() != values.len() {
                self.reject("CloudWatch timestamps and values differ in length");
                continue;
            }
            if s["StatusCode"].as_str().is_some_and(|c| c != "Complete") {
                self.reject("incomplete CloudWatch series")
            }
            let name = pick(s, &["Label", "Id"]);
            let labels = json!({"query_id":s["Id"]});
            for (t, v) in times.iter().zip(values) {
                self.metric(
                    "cloudwatch_metrics",
                    &name,
                    &text(&s["Unit"]),
                    &labels,
                    t,
                    v,
                )
            }
        }
        for p in items(&root["Datapoints"]) {
            for key in ["Average", "Minimum", "Maximum", "Sum", "SampleCount"] {
                if let Some(v) = p.get(key) {
                    self.metric(
                        "cloudwatch_metrics",
                        format!("{} {key}", text(&root["Label"])).trim(),
                        &text(&p["Unit"]),
                        &json!({}),
                        &p["Timestamp"],
                        v,
                    )
                }
            }
        }
    }
    fn otlp(&mut self, root: &Value) {
        for (resources, scopes, records, format) in [
            ("resourceLogs", "scopeLogs", "logRecords", "otlp_log"),
            ("resourceSpans", "scopeSpans", "spans", "otlp_span"),
            ("resourceMetrics", "scopeMetrics", "metrics", "otlp_metric"),
        ] {
            for group in items(&root[resources]) {
                let resource = attrs(&group["resource"]["attributes"]);
                for scope in items(&group[scopes]) {
                    for row in items(&scope[records]) {
                        if records == "metrics" {
                            let name = text(&row["name"]);
                            let unit = text(&row["unit"]);
                            let Some(kind) = [
                                "gauge",
                                "sum",
                                "histogram",
                                "exponentialHistogram",
                                "summary",
                            ]
                            .iter()
                            .find(|k| row.get(**k).is_some()) else {
                                self.reject("unsupported OTLP metric");
                                continue;
                            };
                            for point in items(&row[kind]["dataPoints"]) {
                                let mut labels = resource.clone();
                                if let Some(map) = labels.as_object_mut() {
                                    map.extend(
                                        attrs(&point["attributes"])
                                            .as_object()
                                            .cloned()
                                            .unwrap_or_default(),
                                    );
                                    map.insert("otel.metric.type".into(), json!(kind));
                                }
                                let time = &point["timeUnixNano"];
                                if matches!(*kind, "gauge" | "sum") {
                                    self.metric(
                                        format,
                                        &name,
                                        &unit,
                                        &labels,
                                        time,
                                        point.get("asDouble").unwrap_or(&point["asInt"]),
                                    );
                                } else {
                                    for k in ["count", "sum", "min", "max"] {
                                        if let Some(v) = point.get(k) {
                                            self.metric(
                                                format,
                                                &format!("{name}.{k}"),
                                                if k == "count" { "1" } else { &unit },
                                                &labels,
                                                time,
                                                v,
                                            )
                                        }
                                    }
                                }
                            }
                            continue;
                        }
                        let attributes = attrs(&row["attributes"]);
                        let mut e = base(format, &resource);
                        e.trace_id = text(&row["traceId"]).to_ascii_lowercase();
                        tags::insert(
                            &mut e.tags,
                            "span_id",
                            &text(&row["spanId"]).to_ascii_lowercase(),
                        );
                        let peer = pick(&attributes, &["peer.service", "service.peer.name"]);
                        e.metadata = json!({"attributes":attributes,"peer_service":peer,"parent_span_id":text(&row["parentSpanId"]).to_ascii_lowercase()});
                        e.status = pick(
                            &attributes,
                            &["http.response.status_code", "http.status_code"],
                        )
                        .parse()
                        .ok()
                        .filter(|v| (100..600).contains(v));
                        if records == "spans" {
                            e.original = text(&row["startTimeUnixNano"]);
                            e.message = text(&row["name"]);
                            e.kind = "span".into();
                            if row["status"]["code"] == 2 {
                                e.severity = "error".into()
                            }
                            let end = text(&row["endTimeUnixNano"]).parse::<u64>();
                            if let (Ok(a), Ok(b)) = (e.original.parse::<u64>(), end) {
                                e.latency_ms = b.checked_sub(a).map(|n| n as f64 / 1e6)
                            }
                        } else {
                            e.original = pick(row, &["timeUnixNano", "observedTimeUnixNano"]);
                            e.message = row["body"]["stringValue"]
                                .as_str()
                                .map(str::to_owned)
                                .unwrap_or_else(|| row["body"].to_string());
                            e.severity = match row["severityNumber"].as_u64() {
                                Some(21..) => "critical".into(),
                                Some(17..) => "error".into(),
                                Some(13..) => "warn".into(),
                                _ => text(&row["severityText"]),
                            };
                        }
                        self.push(e, row);
                    }
                }
            }
        }
    }
}
pub(super) fn import(input: &mut Import<'_>, v: &Value, line: u64, format: &str) -> bool {
    let Some(source) = signature(v).or_else(|| {
        matches!(format, "otlp" | "prometheus" | "cloudwatch_metrics").then_some(format)
    }) else {
        return false;
    };
    let mut feed = Feed { input, line };
    match source {
        "prometheus" => feed.prometheus(v),
        "cloudwatch_metrics" => feed.cloudwatch(v),
        _ => feed.otlp(v),
    }
    if feed.line == line {
        feed.reject("no supported telemetry records")
    }
    true
}
