use super::time;
use crate::{Event, InputOptions};
use serde_json::Value;

pub(super) const TIMES: &[&str] = &[
    "timestamp",
    "time",
    "ts",
    "@timestamp",
    "eventTime",
    "EventTime",
    "createdAt",
    "datetime",
    "date",
    "utc",
    "Date",
    "__REALTIME_TIMESTAMP",
    "requestTimeEpoch",
    "startTime",
    "event_time",
    "created_at",
];

fn field(value: &Value, keys: &[&str]) -> String {
    keys.iter()
        .find_map(|k| {
            let v = if k.starts_with('/') {
                value.pointer(k)
            } else {
                value.get(k)
            };
            match v? {
                Value::String(s) if !s.is_empty() => Some(s.clone()),
                Value::Number(n) => Some(n.to_string()),
                _ => None,
            }
        })
        .unwrap_or_default()
}

pub(super) fn signature(v: &Value) -> Option<&'static str> {
    let has = |key: &str| v.get(key).is_some();
    let first = |key: &str| v.get(key).and_then(|a| a.get(0));
    if has("Records")
        || has("eventTime") && has("eventName")
        || has("CloudTrailEvent")
        || has("EventName") && has("EventTime")
    {
        Some("cloudtrail")
    } else if has("services")
        || v["detail-type"] == "ECS Task State Change"
        || has("createdAt") && (has("id") && has("message") || has("events"))
    {
        Some("ecs")
    } else if has("logEvents") || has("logStreamName") || has("ingestionTime") {
        Some("cloudwatch")
    } else if has("httpMethod")
        && has("resourcePath")
        && (has("requestTimeEpoch") || has("requestTime"))
        && (has("requestId") || has("extendedRequestId"))
    {
        Some("apigateway")
    } else if has("__REALTIME_TIMESTAMP") {
        Some("journal")
    } else if has("time") && has("stream") && has("log") {
        Some("docker")
    } else if has("time")
        && v["type"]
            .as_str()
            .is_some_and(|t| t.starts_with("platform."))
        && has("record")
    {
        Some("lambda")
    } else if has("SourceIdentifier") && has("Date") && has("Message") {
        if v["SourceType"]
            .as_str()
            .is_some_and(|ty| ty.starts_with("db-"))
        {
            Some("rds")
        } else if v["SourceType"]
            .as_str()
            .is_some_and(|ty| ty.starts_with("cache-") || ty == "replication-group")
        {
            Some("elasticache")
        } else {
            None
        }
    } else if let Some(obj) = first("Events")
        .or_else(|| first("events"))
        .or_else(|| v.get(0))
    {
        signature(obj)
    } else {
        None
    }
}

pub(super) fn endpoint(request: &str) -> String {
    let url = request.split_ascii_whitespace().nth(1).unwrap_or(request);
    let url = url
        .split_once("://")
        .map_or(url, |(_, host)| host.find('/').map_or("/", |i| &host[i..]));
    url.split(['?', '#']).next().unwrap_or_default().to_owned()
}

pub(super) fn trace_id(value: &str) -> String {
    value
        .split(';')
        .find_map(|s| s.trim().strip_prefix("Root="))
        .unwrap_or(value)
        .to_owned()
}

fn service_name(format: &str) -> &str {
    match format {
        "manual" => "Manual",
        "alb" => "ALB",
        "cloudwatch" => "CloudWatch",
        "apigateway" => "API Gateway",
        "ecs" => "ECS",
        "cloudtrail" => "CloudTrail",
        "lambda" => "Lambda",
        "docker" => "Docker",
        "access" => "HTTP",
        "journal" => "systemd",
        "rds" => "RDS",
        "elasticache" => "ElastiCache",
        _ => "Application",
    }
}

pub(super) fn normalize(event: &mut Event, options: &InputOptions) {
    let unit = match event.format.as_str() {
        "otlp_metric" | "otlp_log" | "otlp_span" => Some(9),
        "cloudwatch" | "apigateway" => Some(3),
        "journal" => Some(6),
        _ => None,
    };
    let zone = if event.timezone.is_empty() {
        &options.timezone
    } else {
        &event.timezone
    };
    if let Ok((utc, zone, precision)) = time::parse(&event.original, zone, options.offset_ms, unit)
    {
        event.utc = Some(utc);
        event.timezone = zone;
        event.precision = precision;
    } else {
        event.timezone = zone.to_owned();
        event.precision = "unknown".into();
    }
    event.offset_ms = options.offset_ms;
    if event.service.is_empty() {
        event.service = service_name(if event.manual {
            "manual"
        } else {
            &event.format
        })
        .into();
    }
}

fn truthy(v: &Value) -> bool {
    v.as_bool().unwrap_or_else(|| {
        v.as_str()
            .is_some_and(|x| x == "1" || x.eq_ignore_ascii_case("true"))
    })
}

// Embedded app fields enrich outer records, but the transport timestamp remains authoritative.
pub(super) fn from_value(v: &Value, parent: &Value, format: &str) -> Result<Event, &'static str> {
    if !v.is_object() {
        return Err("expected an event object");
    }
    let message = field(
        v,
        &[
            "message",
            "msg",
            "@message",
            "log",
            "MESSAGE",
            "Message",
            "eventName",
            "EventName",
            "description",
            "text",
            "action",
            "type",
        ],
    );
    let embedded = if format == "cloudtrail" {
        v["CloudTrailEvent"].as_str()
    } else if matches!(format, "cloudwatch" | "docker") && message.trim().starts_with('{') {
        Some(message.as_str())
    } else {
        None
    };
    let inner = embedded
        .filter(|s| s.len() <= super::LINE_LIMIT)
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let get = |keys: &[&str]| {
        let direct = field(v, keys);
        if direct.is_empty() {
            inner.as_ref().map_or(direct, |inner| field(inner, keys))
        } else {
            direct
        }
    };
    let mut resource = get(&[
        "resource",
        "resource_id",
        "resourceId",
        "resourceArn",
        "arn",
        "taskArn",
        "serviceArn",
        "/resources/0/ARN",
        "/Resources/0/ResourceName",
        "/requestParameters/service",
        "/requestParameters/functionName",
        "SourceIdentifier",
        "_SYSTEMD_UNIT",
    ]);
    if resource.is_empty() {
        resource = field(v, &["logStreamName"]);
    }
    if resource.is_empty() {
        resource = field(
            parent,
            &["serviceArn", "serviceName", "logStream", "logGroup"],
        )
    }
    let mut original = get(TIMES);
    if original.is_empty() {
        original = field(v, &["requestTime", "DateTime", "Timestamp", "Time"])
    }
    let status = get(&[
        "status",
        "status_code",
        "statusCode",
        "http_status",
        "httpStatus",
        "http_status_code",
        "elb_status_code",
    ]);
    let latency = get(&[
        "latency_ms",
        "duration_ms",
        "response_time_ms",
        "responseTimeMs",
        "latency",
        "responseLatency",
        "/record/metrics/durationMs",
    ]);
    let request = get(&["endpoint", "path", "url", "request", "resourcePath"]);
    let mut event = Event {
        original,
        resource,
        format: format.into(),
        manual: format == "manual" || truthy(&v["manual"]),
        service: get(&[
            "service",
            "serviceName",
            "service_name",
            "app",
            "SYSLOG_IDENTIFIER",
        ]),
        timezone: get(&["timezone", "tz"]),
        account: get(&[
            "account",
            "account_id",
            "accountId",
            "recipientAccountId",
            "/userIdentity/accountId",
        ]),
        region: get(&["region", "awsRegion"]),
        resource_type: get(&[
            "resource_type",
            "resourceType",
            "/resources/0/type",
            "SourceType",
        ]),
        kind: get(&["kind", "category"]),
        severity: get(&["severity", "level", "log_level"]),
        message,
        status: status.parse().ok().filter(|n| (100..=599).contains(n)),
        latency_ms: latency
            .parse::<f64>()
            .ok()
            .filter(|ms| ms.is_finite() && *ms >= 0.0),
        endpoint: endpoint(&request),
        request_id: get(&[
            "request_id",
            "requestId",
            "requestID",
            "RequestId",
            "/record/requestId",
            "awsRequestId",
        ]),
        trace_id: trace_id(&get(&[
            "trace_id",
            "dd.trace_id",
            "/attributes/dd.trace_id",
            "traceId",
            "traceID",
            "/record/tracing/value",
        ])),
        error_code: get(&["error_code", "errorCode", "errorType", "/record/errorType"]),
        task_id: get(&["task_id", "taskId", "taskArn"]),
        container_id: get(&["container_id", "containerId", "containerID"]),
        deployment_id: get(&[
            "deployment_id",
            "deploymentId",
            "/responseElements/service/deployments/0/id",
        ]),
        ingested: get(&["ingested", "ingestionTime", "@ingestionTime"]),
        metadata: v.get("metadata").cloned().unwrap_or_default(),
        ..Default::default()
    };
    if let Some(app) = &inner {
        super::tags::extract(&mut event, app);
    }
    super::tags::extract(&mut event, v);
    for key in ["peer_service", "parent_span_id"] {
        let value = get(&[key]);
        if !value.is_empty() && (event.metadata.is_null() || event.metadata.is_object()) {
            event.metadata[key] = Value::String(value);
        }
    }
    if format == "apigateway" {
        event.original = field(v, &["requestTimeEpoch", "requestTime"]);
        event.resource = field(v, &["apiId"]);
        event.resource_type = "AWS::ApiGateway::RestApi".into();
        event.request_id = field(v, &["requestId", "extendedRequestId"]);
        event.trace_id = field(v, &["xrayTraceId", "traceId", "trace_id"]);
        if event.trace_id == "-" {
            event.trace_id.clear();
        }
        let method = field(v, &["httpMethod"]);
        event.endpoint = endpoint(&field(v, &["resourcePath"]));
        if method.is_empty() || event.endpoint.is_empty() || event.request_id.is_empty() {
            return Err("missing API Gateway method, path or request identifier");
        }
        let Some(code) = event.status else {
            return Err("missing or invalid API Gateway status");
        };
        if event.message.is_empty() {
            event.message = format!("HTTP {code} {method} {}", event.endpoint);
        }
    }
    if let Some(app) = inner.filter(|_| format != "cloudtrail") {
        let msg = field(&app, &["message", "msg"]);
        if !msg.is_empty() {
            event.message = msg;
        }
    }
    if format == "cloudtrail" {
        let error = field(v, &["errorMessage"]);
        if !error.is_empty() {
            event.message.push(' ');
            event.message.push_str(&error)
        }
    }
    if format == "journal" && event.severity.is_empty() {
        event.severity = match field(v, &["PRIORITY"]).as_str() {
            "0" | "1" | "2" | "3" => "error",
            "4" => "warn",
            _ => "info",
        }
        .into();
    }
    if format == "ecs" && event.resource_type.is_empty() {
        event.resource_type = "AWS::ECS::Service".into();
    }
    if format == "ecs" {
        let detail = &v["detail"];
        if v["detail-type"] == "ECS Task State Change" {
            event.resource = field(detail, &["group"])
                .trim_start_matches("service:")
                .to_string();
            event.task_id = field(detail, &["taskArn"]);
            let state = field(detail, &["lastStatus"]);
            event.message = format!("{} {}", state, field(detail, &["stoppedReason"]))
                .trim()
                .to_string();
            event.kind = match state.as_str() {
                "RUNNING" => "resource_start",
                "STOPPED" => "resource_stop",
                _ => "other",
            }
            .into();
            event.reference(
                "task_definition",
                &field(detail, &["taskDefinitionArn"]),
                "definition",
                "observed",
            );
            if let Some(containers) = detail["containers"].as_array() {
                for c in containers {
                    event.reference(
                        "container",
                        &field(c, &["containerArn", "runtimeId"]),
                        "container",
                        "observed",
                    );
                }
            }
        }
        let cluster = field(detail, &["clusterArn"]);
        let cluster = if cluster.is_empty() {
            field(parent, &["clusterArn"])
        } else {
            cluster
        };
        if !cluster.is_empty() {
            event.tags.insert("cluster".into(), cluster.clone());
            event.reference("ecs_cluster", &cluster, "cluster", "observed");
        }
        // ECS service events often carry the task and deployment only in parentheses.
        let tag = |prefix: &str| {
            event
                .message
                .split_once(prefix)
                .and_then(|(_, tail)| tail.split_once(')'))
                .map_or("", |(id, _)| id.trim())
        };
        if event.task_id.is_empty() {
            event.task_id = tag("(task ").into();
        }
        if event.deployment_id.is_empty() {
            event.deployment_id = tag("(deployment ").into();
        }
        if event.resource.is_empty() {
            event.resource = tag("(service ").into();
        }
    }
    if event.message.is_empty() {
        event.message = request
    }
    Ok(event)
}
