//! AWS edge logs with distinct transport and HTTP semantics.
use super::object::endpoint;
use crate::Event;
use serde_json::json;
use std::collections::BTreeMap;

pub(super) fn is_nlb(s: &str) -> bool {
    let mut parts = s.split_ascii_whitespace();
    parts.next() == Some("tls") && matches!(parts.next(), Some("2.0" | "3.0"))
}

pub(super) fn nlb(s: &str) -> Result<Event, &'static str> {
    // Up through tls_verify_status, fields have no literal whitespace. In
    // particular, a quoted ALPN list is one field. Certificate subjects may
    // contain spaces and are deliberately excluded from the projection.
    let t: Vec<_> = s.split_ascii_whitespace().take(23).collect();
    if !is_nlb(s) || t.len() < 22 || (t[1] == "3.0" && t.len() < 23) {
        return Err("invalid NLB TLS version or incomplete record");
    }
    let outcome = if t[1] == "3.0" { t[22] } else { "-" };
    let failure = outcome.strip_prefix("Failed:");
    let mut event = Event {
        format: "nlb".into(),
        service: "NLB".into(),
        resource: t[3].into(),
        resource_type: "AWS::ElasticLoadBalancingV2::LoadBalancer".into(),
        original: t[2].into(),
        message: if outcome == "-" {
            "TLS connection closed".into()
        } else {
            format!("TLS connection closed · {outcome}")
        },
        metadata: json!({
            "version":t[1],"time":t[2],"connection_ms":t[7],"handshake_ms":t[8],
            "incoming_tls_alert":t[11],"tls_protocol":t[15],"created_at":t[21],
            "tls_verify_status":outcome
        }),
        ..Default::default()
    };
    // Neither a short TLS connection nor a missing handshake proves failure.
    // Keep transport timings out of request latency distributions.
    if let Some(code) = failure {
        event.kind = "connection_error".into();
        event.severity = "error".into();
        event.error_code = code.into();
    }
    Ok(event)
}

pub(super) fn is_cloudfront(line: &str) -> bool {
    line.starts_with("#Fields:") && line.contains("cs-uri-stem") && line.contains("sc-status")
}

#[derive(Default)]
pub(super) struct CloudFront {
    fields: BTreeMap<String, usize>,
}
impl CloudFront {
    fn header(&mut self, s: &str) -> Result<(), &'static str> {
        self.fields.clear();
        for (idx, key) in s.split_ascii_whitespace().enumerate() {
            if idx >= 256 || self.fields.insert(key.into(), idx).is_some() {
                self.fields.clear();
                return Err("too many or duplicate CloudFront fields");
            }
        }
        if !["date", "time", "cs-uri-stem", "sc-status"]
            .iter()
            .all(|key| self.fields.contains_key(*key))
        {
            self.fields.clear();
            return Err("missing required CloudFront fields");
        }
        Ok(())
    }

    pub(super) fn parse(&mut self, s: &str) -> Result<Option<Event>, &'static str> {
        if let Some(fields) = s.strip_prefix("#Fields:") {
            self.header(fields)?;
            return Ok(None);
        }
        if s.starts_with('#') {
            return Ok(None);
        }
        if self.fields.is_empty() {
            return Err("missing CloudFront W3C #Fields header");
        }
        let cols: Vec<_> = s.split('\t').take(self.fields.len()).collect();
        if cols.len() != self.fields.len() {
            return Err("incomplete CloudFront W3C record");
        }
        let get = |field: &str| self.fields.get(field).map_or("", |&i| cols[i]);
        let status = get("sc-status");
        let code = match status {
            "000" => None,
            s => Some(
                s.parse::<u16>()
                    .ok()
                    .filter(|n| (100..600).contains(n))
                    .ok_or("invalid CloudFront status")?,
            ),
        };
        let path = endpoint(get("cs-uri-stem"));
        let method = get("cs-method");
        let time_taken = get("time-taken");
        let request_id = get("x-edge-request-id");
        let host = get("cs(Host)");
        let message = if code.is_some() {
            format!("HTTP {status} {method} {path}")
        } else {
            format!("Viewer disconnected before response · {method} {path}")
        };
        let detail = get("x-edge-detailed-result-type");
        let response = get("x-edge-response-result-type");
        let result = get("x-edge-result-type");
        let mut event = Event {
            service: "CloudFront".into(),
            format: "cloudfront".into(),
            original: format!("{} {}", get("date"), get("time")),
            timezone: "UTC".into(),
            resource: if host == "-" {
                String::new()
            } else {
                host.into()
            },
            resource_type: "AWS::CloudFront::Distribution".into(),
            request_id: if request_id == "-" {
                String::new()
            } else {
                request_id.into()
            },
            status: code,
            latency_ms: code
                .and_then(|_| time_taken.parse::<f64>().ok())
                .map(|v| v * 1000.0)
                .filter(|v| v.is_finite() && *v >= 0.0),
            message,
            metadata: json!({
                "date":get("date"),"time":get("time"),"edge":get("x-edge-location"),
                "method":method,"path":path,"status":status,"time_taken":time_taken,
                "result":result,"detail":detail,"response_result":response,"request_id":request_id
            }),
            endpoint: path,
            ..Default::default()
        };
        // A generic HTTP 403 or Error is insufficient evidence of a policy
        // block, and a 5xx alone cannot distinguish edge and origin failures.
        let classified = [detail, response, result].into_iter().find_map(|reason| {
            let (kind, severity) = match reason {
                "ClientGeoBlocked" | "InvalidRequestBlocked" => ("edge_block", "warn"),
                "LambdaExecutionError"
                | "LambdaValidationError"
                | "LambdaLimitExceeded"
                | "FunctionExecutionError"
                | "FunctionValidationError"
                | "CapacityExceeded"
                | "LimitExceeded"
                | "InternalError" => ("edge_error", "error"),
                "AbortedOrigin"
                | "OriginCommError"
                | "OriginConnectError"
                | "OriginDnsError"
                | "OriginError"
                | "OriginHeaderTooBigError"
                | "OriginInvalidResponseError"
                | "OriginReadError"
                | "OriginWriteError"
                | "OriginZeroSizeObjectError"
                | "OriginContentRangeLengthError" => ("origin_error", "error"),
                _ => return None,
            };
            Some((kind, severity, reason))
        });
        if let Some((kind, severity, reason)) = classified {
            event.kind = kind.into();
            event.severity = severity.into();
            event.error_code = reason.into();
            event.message.push_str(&format!(" · {reason}"));
        }
        event.reference(
            "cloudfront_edge",
            get("x-edge-location"),
            "edge",
            "observed",
        );
        Ok(Some(event))
    }
}
