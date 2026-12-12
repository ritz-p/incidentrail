use chrono::DateTime;
use incidentrail::{
    Event,
    analysis::{AnalysisConfig, analyze, classify},
};
use serde_json::json;

fn event(id: u64, t: i64, kind: &str, status: Option<u16>) -> Event {
    let mut e = Event {
        id,
        utc: DateTime::from_timestamp(t, 0),
        kind: kind.into(),
        status,
        service: "orders".into(),
        ..Default::default()
    };
    classify(&mut e);
    e
}

#[test]
fn labels_and_severity_respect_explicit_fields() {
    for (format, text, expected) in [
        ("cloudtrail", "UpdateService", "config_change"),
        ("cloudtrail", "ListUsers", "other"),
        ("cloudtrail", "CreateDeployment", "deploy_start"),
        ("ecs", "(service abc) has started 2 tasks", "resource_start"),
        ("ecs", "(task abc) is unhealthy", "health_failed"),
        ("text", "connection refused", "connection_error"),
        ("lambda", "Task timed out after 3 seconds", "timeout"),
        ("text", "deploy failed", "deploy_failed"),
        ("text", "rollback in progress", "rollback"),
        ("manual", "担当者が障害を認知", "recognition"),
        ("manual", "復旧確認", "recovery_confirmed"),
    ] {
        let mut e = Event {
            format: format.into(),
            message: text.into(),
            manual: format == "manual",
            ..Default::default()
        };
        classify(&mut e);
        assert_eq!(e.kind, expected);
    }
    let mut custom = Event {
        kind: "custom".into(),
        severity: "FATAL".into(),
        message: "timeout".into(),
        ..Default::default()
    };
    classify(&mut custom);
    assert_eq!(custom.kind, "custom");
    assert_eq!(custom.severity, "critical");
    assert_eq!(event(1, 0, "", Some(502)).kind, "http_error");
}

#[test]
fn unknown_is_not_a_zero_or_inferred_recovery() {
    let empty = analyze(&[], &AnalysisConfig::default());
    assert_eq!(empty["requests"], 0);
    assert_eq!(empty["latency"]["samples"], 0);
    for value in [
        &empty["error_rate"],
        &empty["latency"]["mean"],
        &empty["latency"]["p95"],
        &empty["slo"]["burn_rate"],
        &empty["duration_ms"],
    ] {
        assert!(value.is_null());
    }
    let mut bad = event(1, 0, "", Some(500));
    let cfg = AnalysisConfig::default();
    assert!(analyze(&[bad.clone(), event(2, 1, "", Some(200))], &cfg)["start"].is_null());
    bad.utc = None;
    let r = analyze(&[bad], &cfg);
    assert_eq!(r["failed"], 1);
    assert_eq!(r["series"], json!([]));
    assert!(r["duration_ms"].is_null());
}

#[test]
fn timeline_has_evidence_and_single_incident_delays() {
    let events = [
        event(1, 0, "", Some(200)),
        event(2, 1, "deploy_start", None),
        event(3, 2, "", Some(503)),
        event(4, 5, "alert", None),
        event(5, 9, "recognition", None),
        event(6, 10, "response_start", None),
        event(7, 12, "alert_resolved", None),
        event(8, 14, "recovery_confirmed", None),
    ];
    let cfg = AnalysisConfig {
        slo_type: "time".into(),
        period_seconds: Some(1000),
        target_pct: 99.0,
        ..Default::default()
    };
    let r = analyze(&events, &cfg);
    assert_eq!(
        r["evidence"],
        json!({"start":3,"end":7,"detected":4,"recognized":5,"response_started":6,"recovery_confirmed":8})
    );
    assert_eq!(r["duration_ms"], 10000);
    assert_eq!(r["recognition_ms"], 7000);
    assert_eq!(r["response_ms"], 8000);
    assert_eq!(r["detection_ms"], 3000);
    assert_eq!(r["confirmation_ms"], 12000);
    assert!(r.get("mttr").is_none());
    assert_eq!(r["baseline"]["requests"], 1);
    assert_eq!(r["during"]["failed"], 1);
    assert_eq!(r["changes"][0]["before"]["failed"], 0);
    assert_eq!(r["changes"][0]["after"]["failed"], 1);
    assert_eq!(r["slo"]["consumed_pct"], 100.0);
    assert_eq!(r["slo"]["assumed"], true);
}

#[test]
fn precise_percentiles_and_slo_budgets() {
    let events: Vec<_> = (1..=100)
        .map(|n| {
            let mut e = event(n, n as i64, "", Some(if n <= 2 { 502 } else { 200 }));
            e.latency_ms = Some(n as f64);
            e.endpoint = "/orders".into();
            e
        })
        .collect();
    let mut cfg = AnalysisConfig {
        period_requests: Some(1000),
        target_pct: 99.0,
        ..Default::default()
    };
    let r = analyze(&events, &cfg);
    assert_eq!(r["requests"], 100);
    assert_eq!(r["statuses"], json!({"502":2,"200":98}));
    assert_eq!(r["errors_by_endpoint"]["/orders"], 2);
    assert_eq!(r["errors_by_service"]["orders"], 2);
    assert_eq!(
        r["latency"],
        json!({"samples":100,"mean":50.5,"p50":50.0,"p90":90.0,"p95":95.0,"p99":99.0,"max":100.0})
    );
    assert_eq!(r["slo"]["sli_pct"], 98.0);
    assert_eq!(r["slo"]["burn_rate"], 2.0);
    assert_eq!(r["slo"]["consumed_pct"], 20.0);
    assert_eq!(r["slo"]["remaining"], 8.0);
    assert_eq!(r["slo"]["repeat_consumed_pct"], 40.0);
    cfg.slo_type = "latency".into();
    cfg.latency_limit_ms = 95.0;
    cfg.period_requests = None;
    let r = analyze(&events, &cfg);
    assert_eq!(r["slo"]["sli_pct"], 95.0);
    assert_eq!(r["slo"]["remaining"], -4.0);
    assert_eq!(r["slo"]["assumed"], false);
    cfg.period_requests = Some(10);
    assert!(analyze(&events, &cfg)["slo"]["budget"].is_null());
    cfg.target_pct = 100.0;
    assert!(cfg.validate().is_err());
}

#[test]
fn correlation_does_not_mistake_order_for_identity() {
    let a = event(1, 0, "deploy_start", None);
    let mut b = event(2, 1, "", Some(500));
    b.request_id = "same".into();
    let mut c = event(3, 2, "", Some(200));
    c.service = "unrelated".into();
    c.trace_id = "same".into();
    let mut d = event(4, 200, "", None);
    d.service = "payments".into();
    d.request_id = "same".into();
    let events = [a, b, c, d];
    let r = analyze(&events, &AnalysisConfig::default());
    let links = r["links"].as_array().unwrap();
    assert_eq!(links.len(), 3);
    assert_eq!(links[0]["kind"], "inferred");
    assert_eq!(links[1]["kind"], "temporal");
    assert_eq!(
        links[2],
        json!({"a":2,"b":4,"kind":"confirmed","reason":"request_id"})
    );
}

#[test]
fn anomalies_record_threshold_period_and_evidence() {
    let events: Vec<_> = (0..40)
        .map(|n| {
            let mut e = event(
                n,
                (n / 5).min(5) as i64,
                "",
                Some(if n >= 25 { 500 } else { 200 }),
            );
            e.latency_ms = Some(if n >= 25 { 800.0 } else { 15.0 });
            e.resource = "resource_1".into();
            e
        })
        .collect();
    let r = analyze(&events, &AnalysisConfig::default());
    let flags = r["anomalies"].as_array().unwrap();
    assert!(
        flags
            .iter()
            .any(|x| x["reason"] == "high HTTP error rate (%)")
    );
    assert!(
        flags
            .iter()
            .any(|x| x["reason"] == "traffic above moving average")
    );
    assert!(
        flags
            .iter()
            .any(|x| x["reason"] == "latency above rolling baseline (ms)")
    );
    for f in flags {
        assert!(f["value"].is_number() && f["threshold"].is_number());
        assert!(f["from"].is_string() && f["to"].is_string());
        assert_eq!(f["estimated"], true);
        assert!(!f["ids"].as_array().unwrap().is_empty());
    }
}

#[test]
fn missing_logs_report_the_gap_and_reference_both_boundaries() {
    let r = analyze(
        &[event(1, 0, "", Some(200)), event(2, 7, "", Some(200))],
        &AnalysisConfig::default(),
    );
    let gap = &r["anomalies"][0];
    assert_eq!(gap["ids"], json!([1, 2]));
    assert_eq!(gap["value"], 6.0);
    assert_eq!(gap["from"], "1970-01-01T00:00:01Z");
    assert_eq!(gap["to"], "1970-01-01T00:00:07Z");
}

#[test]
fn sparse_time_axes_and_repeated_ids_stay_bounded() {
    let events: Vec<_> = (0..10_010)
        .map(|n| {
            let mut e = event(n, 1_000_000 * n as i64, "", Some(200));
            e.trace_id = "batch".into();
            e
        })
        .collect();
    let r = analyze(&events, &AnalysisConfig::default());
    assert_eq!(r["links_truncated"], true);
    assert!(r["series"].as_array().unwrap().len() <= 1441);
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::with_cases(32))]
    #[test]
    fn successes_and_failures_partition_http(codes in proptest::collection::vec(100u16..600,0..65)){
        let records:Vec<_>=codes.iter().enumerate().map(|(id,&s)|event(id as u64,0,"",Some(s))).collect();
        let r=analyze(&records,&AnalysisConfig::default());
        proptest::prop_assert_eq!(r["failed"].as_u64().unwrap()+r["success"].as_u64().unwrap(),codes.len() as u64);
        proptest::prop_assert_eq!(r["failed"].as_u64().unwrap(),codes.iter().filter(|&&s|s>=400).count() as u64);
    }
}
