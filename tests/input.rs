use flate2::{Compression, write::GzEncoder};
use incidentrail::{
    Detection, Event, InputOptions, Issue,
    input::{read, timestamp},
};
use std::io::Write;

fn parse(data: &[u8], path: &str, options: InputOptions) -> (Detection, Vec<Event>, Vec<Issue>) {
    let (mut logs, mut errors) = (vec![], vec![]);
    let detection = read(data, path, &options, |entry| match entry {
        Ok(v) => logs.push(v),
        Err(e) => errors.push(e),
    });
    (detection, logs, errors)
}

fn one(raw: &str, name: &str, format: &str) -> Event {
    let (det, mut events, issues) = parse(raw.as_bytes(), name, InputOptions::default());
    assert!(issues.is_empty(), "{issues:?}");
    assert_eq!(det.format, format);
    assert!(det.confidence > 50);
    assert_eq!(events.len(), 1);
    let e = events.pop().unwrap();
    assert_eq!(e.format, format);
    e
}

#[test]
fn unify_epoch_precision_and_offsets() {
    let cases = [
        ("2026-01-01T00:00:00Z", "s"),
        ("2026-01-01T09:00:00.000+09:00", "ms"),
        ("2026-01-01 09:00:00 JST", "s"),
        ("2026-01-01 00:00:00 UTC", "s"),
        ("2025-12-31 16:00:00-0800", "s"),
        ("01/Jan/2026:09:00:00 +0900", "s"),
        ("20260101T000000Z", "s"),
        ("1767225600", "s"),
        ("1767225600.000", "ms"),
        ("1767225600000", "ms"),
        ("1767225600000000", "us"),
        ("1767225600000000000", "ns"),
    ];
    for (s, precision) in cases {
        let (date, _, p) =
            timestamp(s, "America/New_York", 0).unwrap_or_else(|e| panic!("{s} {e}"));
        assert_eq!(date.timestamp_millis(), 1767225600000, "{s}");
        assert_eq!(p, precision, "{s}");
    }
    assert_eq!(
        timestamp("-0.25", "", 0).unwrap().0.timestamp_millis(),
        -250
    );
    assert_eq!(
        timestamp("1767225600000000001", "", 0)
            .unwrap()
            .0
            .timestamp_subsec_nanos(),
        1
    );
    for s in [
        "-",
        "",
        "....",
        "123.123456789123",
        "1999-13-40T11:00:00Z",
        "999999999999999999999999",
    ] {
        assert!(timestamp(s, "", 0).is_err(), "{s}");
    }
}
#[test]
fn naive_and_dst_remain_explicit() {
    for zone in ["", "Mars/Base"] {
        assert!(timestamp("2026-01-01 01:00:00", zone, 0).is_err())
    }
    for local in ["2026-03-08 02:10:00", "2026-11-01 01:15:00"] {
        assert!(timestamp(local, "America/New_York", 0).is_err())
    }
    let s = "2026-01-01 09:00:00.250";
    let unknown = one(&format!("{s} unknown"), "unknown.log", "text");
    assert!(unknown.utc.is_none());
    let (_, logs, errors) = parse(
        format!("{s} correction").as_bytes(),
        "clock.log",
        InputOptions {
            timezone: "Asia/Tokyo".into(),
            offset_ms: -500,
            ..Default::default()
        },
    );
    assert!(errors.is_empty());
    assert_eq!(logs[0].original, s);
    assert_eq!(logs[0].offset_ms, -500);
    assert_eq!(logs[0].timezone, "Asia/Tokyo");
    assert_eq!(logs[0].utc.unwrap().timestamp_millis(), 1767225599750);
}

#[test]
fn alb_handles_unknown_trailing_fields_and_quotes() {
    let s = r#"https 2026-01-01T00:00:00.123456Z app/demo/alb 192.0.2.2:123 192.0.2.4:80 0.001 0.123 0.009 502 502 104 200 "GET https://api.example.org:443/v1/orders?a=b HTTP/1.1" "browser 1.0" TLS_AES TLSv1.3 - "Root=1-example;Parent=sample" "api.example.org" "-" 0 2026-01-01T00:00:00Z "forward" "-" "TargetError" "192.0.2.4:80" "502" "-" "-" future-field"#;
    let e = one(s, "opaque", "alb");
    assert_eq!(e.service, "ALB");
    assert_eq!(e.status, Some(502));
    assert_eq!(e.latency_ms, Some(123.0));
    assert_eq!(e.endpoint, "/v1/orders");
    assert_eq!(e.trace_id, "1-example");
    assert_eq!(e.error_code, "TargetError");
    assert_eq!(e.precision, "us");
    assert_eq!(e.raw, s);
    assert!(
        one(&s.replace("0.123 ", "-1 "), "opaque", "alb")
            .latency_ms
            .is_none()
    );
    let (_, logs, issues) = parse(b"http xxx", "sample", Default::default());
    assert!(logs.is_empty());
    assert_eq!(issues.len(), 1);
}
#[test]
fn aws_envelopes_and_cli() {
    let e = one(
        r#"{
        "Records": [
            {"eventTime":"2026-01-01T00:00:00Z","eventName":"UpdateService","awsRegion":"eu-west-1","requestID":"req-1","recipientAccountId":"111111111111","requestParameters":{"service":"cart"},"future":[1,2]}
        ]
    }"#,
        "cloud.json",
        "cloudtrail",
    );
    assert_eq!(e.resource, "cart");
    assert_eq!(e.region, "eu-west-1");
    assert_eq!(e.message, "UpdateService");
    assert_eq!(e.request_id, "req-1");
    assert_eq!(e.account, "111111111111");
    let lookup = one(
        r#"{"Events":[{"EventTime":"2026-01-01T10:00:00+10:00","EventName":"Modify","CloudTrailEvent":"{\"requestID\":\"req-1\"}"}]}"#,
        "cloud.json",
        "cloudtrail",
    );
    assert_eq!(lookup.utc, e.utc);
    assert_eq!(lookup.request_id, "req-1");
    let cw = one(
        r#"{"events":[{"timestamp":1767225600000,"message":"{\"level\":\"ERROR\",\"message\":\"boom\",\"request_id\":\"req-1\"}","ingestionTime":1767225609022,"logStreamName":"svc/a"}]}"#,
        "cw",
        "cloudwatch",
    );
    assert_eq!(cw.utc, lookup.utc);
    assert_eq!(cw.resource, "svc/a");
    assert_eq!(cw.message, "boom");
    assert_eq!(cw.request_id, "req-1");
    assert_eq!(cw.ingested, "1767225609022");
    let subscription = one(
        r#"{"logEvents":[{"timestamp":5,"message":"hello"}],"logStream":"x"}"#,
        "stream",
        "cloudwatch",
    );
    assert_eq!(subscription.utc.unwrap().timestamp_millis(), 5);
    assert_eq!(subscription.resource, "x");
    let ecs = r#"{"services":[{"serviceName":"a","events":[{"createdAt":1767225600.125,"message":"start"}]},{"serviceArn":"b","events":[{"createdAt":"2026-01-01T00:00:01Z","message":"stopped"}]}]}"#;
    let (det, logs, issues) = parse(ecs.as_bytes(), "service", Default::default());
    assert_eq!(det.format, "ecs");
    assert!(issues.is_empty());
    assert_eq!(logs[0].utc.unwrap().timestamp_millis(), 1767225600125);
    assert_eq!(logs[0].resource, "a");
    assert_eq!(logs[1].line, 2);
    assert_eq!(logs[1].resource, "b");
}
#[test]
fn optional_formats() {
    let nginx = one(
        r#"192.0.2.2 - - [01/Jan/2026:09:00:00 +0900] "GET /cart HTTP/1.1" 408 32 "-" "Agent""#,
        "nginx.access",
        "access",
    );
    assert_eq!(nginx.utc.unwrap().timestamp(), 1767225600);
    assert_eq!(nginx.status, Some(408));
    let lambda = one(
        r#"{"time":"2026-01-01T00:00:00Z","type":"platform.report","record":{"requestId":"rid","metrics":{"durationMs":180.7}}}"#,
        "l",
        "lambda",
    );
    assert_eq!(lambda.request_id, "rid");
    assert_eq!(lambda.latency_ms, Some(180.7));
    let docker = one(
        r#"{"stream":"stderr","time":"2026-01-01T00:00:00.000000001Z","log":"container failed\n"}"#,
        "d",
        "docker",
    );
    assert_eq!(docker.precision, "ns");
    let journal = one(
        r#"{"MESSAGE":"test","PRIORITY":"3","__REALTIME_TIMESTAMP":"123456","_SYSTEMD_UNIT":"api.service"}"#,
        "j",
        "journal",
    );
    assert_eq!(journal.utc.unwrap().timestamp_micros(), 123456);
    assert_eq!(journal.severity, "error");
    for (ty, fmt) in [("db-instance", "rds"), ("cache-cluster", "elasticache")] {
        let events = serde_json::json!({"Events":[{"Date":"2026-01-01T00:00:00Z","Message":"restart","SourceType":ty,"SourceIdentifier":"node"}]});
        let event = one(&events.to_string(), "events.json", fmt);
        assert_eq!(event.resource, "node");
        assert_eq!(event.message, "restart");
    }
}
#[test]
fn manual_csv_json_text() {
    let csv = "\u{FEFF}timestamp,kind,message\r\n2026-01-01T00:00:00Z,recognition,\"hello,\r\nworld\"\r\n";
    let e = one(csv, "manual.csv", "manual");
    assert!(e.manual);
    assert_eq!(e.kind, "recognition");
    assert_eq!(e.line, 2);
    assert_eq!(e.message, "hello,\r\nworld");
    let tsv = one("ts\tstatus\tpath\n1767225600\t204\t/api", "opaque", "csv");
    assert_eq!(tsv.status, Some(204));
    let json = one(
        r#"[{"timestamp":"2026-01-01T00:00:00Z","manual":true,"message":"hello"}]"#,
        "events.json",
        "json",
    );
    assert!(json.manual);
    let text = one(
        "2026-01-01T00:00:00Z ERROR service=API request_id=xyz\n  at file.rs:3\nCaused by: timeout",
        "app.log",
        "text",
    );
    assert_eq!(text.service, "API");
    assert_eq!(text.request_id, "xyz");
    assert!(text.message.contains("timeout"));
    assert_eq!(text.line, 1);
}
#[test]
fn corrupt_rows_are_visible_and_recoverable() {
    let s = b"{\"timestamp\":1}\r\n{broken\r\n\xffjunk\r\n{\"message\":\"no time\"}\nnull";
    let (det, logs, errors) = parse(s, "events.jsonl", Default::default());
    assert_eq!(det.format, "jsonl");
    assert_eq!(logs.len(), 2);
    assert_eq!(
        errors.iter().map(|i| i.line).collect::<Vec<_>>(),
        vec![2, 3, 5]
    );
    assert!(
        errors
            .iter()
            .all(|i| !i.reason.is_empty() && !i.hint.is_empty() && i.source == "events.jsonl")
    );
    assert_eq!(logs[1].line, 4);
    assert!(logs[1].utc.is_none());
    for (s, path) in [
        ("", "empty.log"),
        ("[]", "events.json"),
        ("{\"events\":[", "e.json"),
        ("ts,message\n1,\"foo", "e.csv"),
        ("time,x\n1", "e.csv"),
        ("not gzip", "file.gz"),
    ] {
        let (_, logs, errors) = parse(s.as_bytes(), path, Default::default());
        assert!(logs.is_empty(), "{path}");
        assert!(!errors.is_empty(), "{path}");
    }
    let long = format!("{}\n2026-01-01T00:00:00Z ok", "x".repeat(1024 * 1024 + 100));
    let (_, logs, errors) = parse(long.as_bytes(), "e.log", Default::default());
    assert_eq!(errors[0].line, 1);
    assert_eq!(logs[0].line, 2);
}
#[test]
fn concatenated_gzip_without_extension_and_broken_tail() {
    let mut data = Vec::new();
    for n in 0..2 {
        let mut encoder = GzEncoder::new(&mut data, Compression::default());
        writeln!(&mut encoder, "2026-01-01T00:00:0{n}Z ok").unwrap();
        encoder.finish().unwrap();
    }
    let (_, events, issues) = parse(&data, "opaque", Default::default());
    assert_eq!(events.len(), 2);
    assert!(issues.is_empty());
    data.pop();
    assert!(!parse(&data, "opaque", Default::default()).2.is_empty());
}

#[test]
fn overrides_and_embedded_resources() {
    let options = InputOptions {
        format: "manual".into(),
        ..Default::default()
    };
    let (det, events, issues) = parse(
        b"timestamp,kind,token\n42,recognition,example",
        "opaque",
        options,
    );
    assert_eq!(det.confidence, 100);
    assert!(issues.is_empty());
    assert!(events[0].manual);
    assert_eq!(events[0].metadata["token"], "example");
    let cw = one(
        r#"{"timestamp":1767225600000,"logStreamName":"stream1","message":"{\"resource\":\"node2\"}"}"#,
        "app",
        "cloudwatch",
    );
    assert_eq!(cw.resource, "node2");
    let ecs = one(
        r#"{"createdAt":1767225600,"id":"e1","message":"(service s) (task t1) (deployment d2) failed"}"#,
        "app",
        "ecs",
    );
    assert_eq!(ecs.task_id, "t1");
    assert_eq!(ecs.deployment_id, "d2");
}

#[test]
fn stream_past_detection_window() {
    let input = "{\"ts\":1767225600,\"message\":\"ok\"}\n".repeat(10_000);
    let mut n = 0;
    let detected = read(
        input.as_bytes(),
        "opaque",
        &InputOptions::default(),
        |record| {
            let event = record.unwrap();
            n += 1;
            assert_eq!(event.line, n);
            assert_eq!(event.utc.unwrap().timestamp(), 1767225600);
        },
    );
    assert_eq!(detected.format, "jsonl");
    assert_eq!(n, 10_000);
}

#[test]
fn nlb_tls_failures_are_not_http_requests() {
    let row = r#"tls 3.0 2026-01-01T00:00:00Z net/demo/0123 listener 192.0.2.12:123 192.0.2.10:443 10 4 23 456 - - - AES tlsv13 - placeholder.test h2 h2 "h2","http/1.1" 2025-12-31T23:59:59Z Failed:ClientCertUntrusted "CN=private_client,O=Example Company" - - future"#;
    let mut event = one(row, "nlb.log", "nlb");
    assert_eq!(event.utc.unwrap().timestamp(), 1767225600);
    assert_eq!(event.kind, "connection_error");
    assert_eq!(event.error_code, "ClientCertUntrusted");
    assert!(event.status.is_none());
    assert!(event.latency_ms.is_none());
    assert_eq!(event.metadata["handshake_ms"], "4");
    let stats = incidentrail::analysis::analyze(std::slice::from_ref(&event), &Default::default());
    assert_eq!(stats["requests"], 0);
    assert_eq!(stats["latency"]["samples"], 0);
    assert!(event.raw.contains("private_client"));
    incidentrail::privacy::Mask::new(vec![]).event(&mut event);
    assert!(
        !serde_json::to_string(&event)
            .unwrap()
            .contains("private_client")
    );
    let no_zone = one(
        &row.replace("00:00:00Z", "00:00:00")
            .replace("Failed:ClientCertUntrusted", "Success"),
        "a",
        "nlb",
    );
    assert!(no_zone.utc.is_none());
    assert!(no_zone.error_code.is_empty());
}

#[test]
fn cloudfront_w3c_obeys_fields_and_utc() {
    let input = concat!(
        "#Version: 1.0\n",
        "#Fields: date time cs-method cs(Host) cs-uri-stem cs-uri-query cs(Cookie) sc-status time-taken x-edge-request-id future\n",
        "2026-01-01\t00:00:00\tGET\tedge.example.test\t/cart\tp=private_query\tid=private_cookie\t502\t0.375\treq42\t-\n",
        "#Fields: time date sc-status cs-uri-stem\n",
        "00:00:01\t2026-01-01\t000\t/index\n"
    );
    let (det, mut logs, errors) = parse(
        input.as_bytes(),
        "opaque",
        InputOptions {
            timezone: "Asia/Tokyo".into(),
            ..Default::default()
        },
    );
    assert_eq!(det.format, "cloudfront");
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(logs.len(), 2);
    let event = &mut logs[0];
    assert_eq!(event.line, 3);
    assert_eq!(event.service, "CloudFront");
    assert_eq!(event.utc.unwrap().timestamp(), 1767225600);
    assert_eq!(event.resource, "edge.example.test");
    assert_eq!(event.endpoint, "/cart");
    assert_eq!(event.status, Some(502));
    assert_eq!(event.request_id, "req42");
    assert_eq!(event.latency_ms, Some(375.));
    incidentrail::privacy::Mask::new(vec![]).event(event);
    assert!(!serde_json::to_string(event).unwrap().contains("private_"));
    assert!(logs[1].status.is_none());
    assert_eq!(logs[1].line, 5);
}

#[test]
fn rest_gateway_json_clf_and_epoch() {
    let raw = r#"{"requestTime":"01/Jan/2026:09:00:00 +0900","resourcePath":"/cart/{id}","httpMethod":"PUT","status":"403","responseLatency":"50","requestId":"r","apiId":"api-demo","xrayTraceId":"1-abc"}"#;
    let gateway = one(raw, "gw.jsonl", "apigateway");
    assert_eq!(gateway.utc.unwrap().timestamp(), 1767225600);
    assert_eq!(gateway.status, Some(403));
    assert_eq!(gateway.latency_ms, Some(50.0));
    assert_eq!(gateway.endpoint, "/cart/{id}");
    assert_eq!(gateway.request_id, "r");
    assert_eq!(gateway.trace_id, "1-abc");
    assert_eq!(gateway.resource, "api-demo");
    let epoch = one(
        r#"{"requestTimeEpoch":100,"requestTime":"ignored","resourcePath":"/login","httpMethod":"POST","extendedRequestId":"edge-id","status":200}"#,
        "gw",
        "apigateway",
    );
    assert_eq!(epoch.utc.unwrap().timestamp_millis(), 100);
    assert_eq!(epoch.request_id, "edge-id");
}

#[test]
fn malformed_edge_records_are_diagnosed() {
    for (fmt, raw) in [
        (
            "cloudfront",
            "#Fields: date time sc-status cs-uri-stem\n2026-01-01\t00:00:00\t200",
        ),
        ("cloudfront", "2026-01-01\t00:00:00\t200\t/x"),
        ("nlb", "tls 3.0 2026-01-01T00:00:00Z"),
        (
            "apigateway",
            r#"{"requestId":"r","httpMethod":"GET","resourcePath":"/","status":"X"}"#,
        ),
    ] {
        let options = InputOptions {
            format: fmt.into(),
            ..Default::default()
        };
        let (_, events, issues) = parse(raw.as_bytes(), "opaque", options);
        assert!(events.is_empty(), "{fmt}");
        assert_eq!(issues.len(), 1, "{fmt}");
    }
}

proptest::proptest! {
    #[test]
    fn nanos_round_trip(ns in 1_000_000_000_000_000_000_i64..=2_000_000_000_000_000_000_i64, ms in -20000_i64..=20000_i64){
        let v=timestamp(&ns.to_string(),"",ms).unwrap().0;
        proptest::prop_assert_eq!(v.timestamp_nanos_opt(),Some(ns+ms*1_000_000));
    }
}
