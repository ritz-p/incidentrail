use incidentrail::{
    analyze_bytes,
    engine::{Config, Engine, Report, Select},
};
use serde_json::{Value, json};

const HEALTH: &str = include_str!("../examples/platform/health.json");
const PI: &str = include_str!("../examples/platform/db.json");
const K8S: &str = include_str!("../examples/platform/k8s.json");
const PODS: &str = include_str!("../examples/platform/pods.jsonl");
const WAF: &str = include_str!("../examples/platform/waf.jsonl");
const FLOW: &str = include_str!("../examples/platform/flow.txt");
const EDGE: &str = include_str!("../examples/platform/edge.txt");

fn report(files: &[(&str, &str)], forced: bool) -> Report {
    let mut engine = Engine::new(Config::default(), Select::default(), 100, false).unwrap();
    for (format, raw) in files {
        engine
            .ingest(
                raw.as_bytes(),
                "synthetic",
                if forced { format } else { "" },
            )
            .unwrap();
    }
    engine.finish(false, false)
}
fn check_masked(r: &Report, forbidden: &[&str]) {
    let json = serde_json::to_string(r).unwrap();
    for word in forbidden {
        assert!(!json.contains(word), "unexpected {word} in report")
    }
}
#[test]
fn fixture_detection_and_forcing() {
    let files = [
        ("vpc_flow", FLOW),
        ("cloudfront", EDGE),
        ("waf", WAF),
        ("performance_insights", PI),
        ("kubernetes", K8S),
        ("kubernetes", PODS),
        ("aws_health", HEALTH),
    ];
    for forced in [false, true] {
        let r = report(&files, forced);
        assert_eq!(
            (r.total, r.failed, r.unknown, r.observed_requests),
            (15, 0, 0, 3),
            "{:?}",
            r.issues
        );
        for (f, (name, _)) in r.files.iter().zip(files) {
            assert_eq!(f.format, name)
        }
        check_masked(
            &r,
            &[
                "123456789012",
                "111111111111",
                "eni-demo",
                "192.0.2.5",
                "vpc-demo",
                "demo-rule",
                "shop-api",
                "team-a",
                "node-demo",
                "db-demo",
            ],
        );
    }
}

#[test]
fn flows_are_intervals_without_http_status() {
    let r = report(&[("vpc_flow", FLOW)], false);
    assert_eq!(r.events[0].kind, "flow_accept");
    assert_eq!(r.events[1].kind, "flow_reject");
    assert_eq!(r.events[1].metadata["dstport"], 443);
    assert_eq!(r.events[1].metadata["bytes"], 52);
    assert_eq!(r.events[2].kind, "flow_skipped");
    assert!(r.events[2].metadata["bytes"].is_null());
    assert!(r.events[0].resources.iter().any(|r| r.kind == "eni"));
    let row = "2 123456789012 eni-demo - - - - - - - 1767225600 1767225660 - NODATA";
    let r = report(&[("vpc_flow", row)], false);
    assert_eq!(r.events[0].kind, "flow_nodata");
    assert_eq!(r.observed_requests, 0);
    let invalid = FLOW.replace("41013", "70000");
    let r = report(&[("vpc_flow", &invalid)], true);
    assert_eq!((r.failed, r.total), (1, 2));
    assert_eq!(r.issues[0].line, 3);
}

#[test]
fn waf_evidence_does_not_invent_http_responses() {
    let mut v: Value = serde_json::from_str(WAF.lines().next().unwrap()).unwrap();
    v["httpRequest"]["headers"] = json!([{"name":"x-unusual-header","value":"WAF_CANARY"}]);
    v["httpRequest"]["uri"] = json!("/checkout?extra=WAF_CANARY");
    v["httpRequest"]["args"] = json!("WAF_CANARY");
    let r = report(&[("waf", &v.to_string())], false);
    let e = &r.events[0];
    assert_eq!(e.kind, "waf_block");
    assert!(e.status.is_none());
    assert_eq!(e.endpoint, "/checkout");
    assert_eq!(e.region, "us-west-2");
    assert!(e.resources.iter().any(|r| r.kind == "waf_rule"));
    assert!(e.resources.iter().any(|r| r.kind == "alb"));
    check_masked(&r, &["WAF_CANARY", "demo-rule", "app/demo/abcd"]);
    let r = report(&[("cloudfront", EDGE)], false);
    assert_eq!(r.events[0].kind, "edge_block");
    assert_eq!(r.events[1].kind, "edge_error");
    assert_eq!(r.events[2].kind, "origin_error");
    let generic = EDGE.replace("ClientGeoBlocked", "Error");
    assert_eq!(
        report(&[("cloudfront", &generic)], false).events[0].kind,
        "http_error"
    );
}

#[test]
fn db_load_wait_groups_and_invalid_series() {
    let mut v: Value = serde_json::from_str(PI).unwrap();
    v["MetricList"].as_array_mut().unwrap().push(json!({
        "Key":{"Metric":"db.load.avg","Dimensions":{"db.sql.statement":"SQL_CANARY"}},
        "DataPoints":[{"Timestamp":1767225600.0,"Value":1.2}]
    }));
    let r = report(&[("performance_insights", &v.to_string())], false);
    assert_eq!((r.total, r.failed, r.observed_requests), (3, 1, 0));
    assert_eq!(r.events[0].kind, "metric");
    assert_eq!(r.events[0].metadata["series"], "total");
    assert_eq!(
        r.events[1].metadata["labels"]["wait_event"],
        "IO:DataFileRead"
    );
    assert_eq!(r.events[1].metadata["unit"], "AAS");
    check_masked(&r, &["SQL_CANARY"]);
}

#[test]
fn kubernetes_joins_only_declared_scope() {
    let other = PODS.replace("team-a", "team-b");
    let generation = PODS.replace("pod-123", "pod-222");
    let r = report(
        &[
            ("kubernetes", K8S),
            ("kubernetes", PODS),
            ("kubernetes", &other),
            ("kubernetes", &generation),
        ],
        false,
    );
    let key = |n: usize, kind: &str| {
        r.events[n]
            .resources
            .iter()
            .find(|r| r.kind == kind)
            .unwrap()
            .key
            .clone()
    };
    assert_eq!(r.events[0].severity, "error");
    assert_eq!(r.events[0].metadata["count"], 3);
    assert_eq!(key(0, "k8s_pod"), key(1, "k8s_pod"));
    assert_eq!(key(1, "k8s_deployment"), key(4, "k8s_deployment"));
    assert_ne!(key(1, "k8s_pod"), key(2, "k8s_pod"));
    assert_ne!(key(1, "k8s_pod"), key(3, "k8s_pod"));
    assert_ne!(key(1, "k8s_namespace"), key(2, "k8s_namespace"));
    assert_eq!(key(1, "k8s_node"), key(2, "k8s_node"));
}

#[test]
fn health_requires_time_service_affected_account_region_and_entity() {
    let outside = PI.replace("123456789012", "111111111111");
    let elsewhere = PI.replace("us-west-2", "us-east-1");
    let other = PI.replace("db-demo", "db-other");
    let r = report(
        &[
            ("aws_health", HEALTH),
            ("performance_insights", PI),
            ("performance_insights", &outside),
            ("performance_insights", &elsewhere),
            ("performance_insights", &other),
        ],
        false,
    );
    let h = &r.events[0];
    assert_eq!(h.region, "us-west-2");
    assert_eq!(h.metadata["candidate_ids"], json!([2, 4]));
    assert_eq!(h.metadata["match_basis"], "scope_time_entity");
    assert_ne!(
        r.events[1].metadata["labels"]["resource"],
        r.events[7].metadata["labels"]["resource"]
    );
    assert_eq!(h.utc.unwrap().timestamp(), 1767225600);
    let public = HEALTH.replace("ACCOUNT_SPECIFIC", "PUBLIC");
    let r = report(
        &[("aws_health", &public), ("performance_insights", PI)],
        false,
    );
    assert_eq!(r.events[0].metadata["candidate_ids"], json!([]));
    let bad = HEALTH.replace("00:01:00 GMT", "00:00:00 GMT");
    assert_eq!(
        analyze_bytes("x.json", bad.as_bytes(), Config::default(), 10)
            .unwrap()
            .failed,
        1
    );
}

#[test]
fn health_never_uses_delivery_account_or_open_windows() {
    let mut notice: Value = serde_json::from_str(HEALTH).unwrap();
    notice["account"] = json!("123456789012");
    notice["detail"]["affectedAccount"] = Value::Null;
    notice["detail"]["eventDescription"] = json!([{"latestDescription":"HEALTH_CANARY"}]);
    let r = report(
        &[
            ("aws_health", &notice.to_string()),
            ("performance_insights", PI),
        ],
        false,
    );
    assert!(r.events[0].account.is_empty());
    assert_eq!(r.events[0].metadata["candidate_ids"], json!([]));
    check_masked(&r, &["HEALTH_CANARY"]);
    notice["detail"]["affectedAccount"] = json!("123456789012");
    notice["detail"]["endTime"] = Value::Null;
    let r = report(
        &[
            ("aws_health", &notice.to_string()),
            ("performance_insights", PI),
        ],
        false,
    );
    assert_eq!(r.events[0].metadata["candidate_ids"], json!([]));
}

#[test]
fn missing_identity_and_unknown_dimensions_are_not_invented() {
    let pod = PODS.replace("team-a", "");
    let invalid = report(
        &[
            ("kubernetes", &pod),
            ("waf", "{}"),
            ("performance_insights", "{}"),
            ("aws_health", "{}"),
        ],
        true,
    );
    assert_eq!((invalid.total, invalid.failed), (0, 4));
    let record = r#"{"time":"2026-01-01T00:00:01Z","log":"starting","kubernetes":{"namespace_name":"demo","pod_name":"api-7c7cbfb9-mt5kb","labels":{"tenant":"POD_CANARY"}}}"#;
    let r = report(&[("kubernetes", record)], false);
    assert!(
        !r.events[0]
            .resources
            .iter()
            .any(|r| r.kind == "k8s_deployment")
    );
    check_masked(&r, &["POD_CANARY", "api-7c7cbfb9-mt5kb"]);
}
