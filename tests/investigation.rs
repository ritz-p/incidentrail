use chrono::DateTime;
use incidentrail::{
    Event, ResourceRef,
    analysis::{AnalysisConfig, analyze},
};
use serde_json::{Value, json};

fn row(id: u64, t: i64, service: &str, failed: bool) -> Event {
    let mut e = Event {
        id,
        utc: DateTime::from_timestamp(t, 0),
        service: service.into(),
        format: "jsonl".into(),
        status: Some(if failed { 503 } else { 200 }),
        kind: if failed { "http_error" } else { "request" }.into(),
        latency_ms: Some(if failed { 200. } else { 20. }),
        message: format!("cannot fetch order {id} from 192.0.2.{id}"),
        ..Default::default()
    };
    e.tags.insert("env".into(), "prod".into());
    e
}

fn investigate(events: &[Event]) -> Value {
    let cfg = AnalysisConfig {
        window_seconds: 10,
        proximity_seconds: 3,
        min_requests: 2,
        ..Default::default()
    };
    analyze(events, &cfg)["investigation"].take()
}

#[test]
fn edges_need_explicit_evidence_and_unique_parent_in_scope() {
    let mut child = row(1, 1, "db", true);
    child.trace_id = "trace-1".into();
    child.metadata = json!({"parent_span_id":"span-a"});
    let mut parent = row(2, 2, "app", true);
    parent.trace_id = "trace-1".into();
    parent.tags.insert("span_id".into(), "span-a".into());
    let mut other = parent.clone();
    other.id = 3;
    other.service = "admin".into();
    other.account = "another".into();
    let mut rows = vec![child, parent, other, row(4, 3, "frontend", true)];
    let r = investigate(&rows);
    assert_eq!(r["dependencies"].as_array().unwrap().len(), 1);
    let edge = &r["dependencies"][0];
    assert_eq!(edge["from"], "app");
    assert_eq!(edge["to"], "db");
    assert_eq!(edge["basis"], "parent_span");
    assert_eq!(edge["evidence"], json!([2, 1]));
    rows[2].account.clear();
    assert_eq!(investigate(&rows)["dependencies"], json!([]));
}

#[test]
fn episode_orders_services_without_inferring_dependencies() {
    let mut rows = vec![
        row(1, 1, "db", true),
        row(2, 2, "api", true),
        row(3, 3, "lb", true),
        row(4, 3, "worker", true),
        row(5, 7, "api", true),
        row(6, 9, "other", true),
    ];
    rows[3].tags.insert("env".into(), "stage".into());
    rows[5].utc = None;
    rows[0].resources.push(ResourceRef {
        key: "r1".into(),
        ..Default::default()
    });
    let r = investigate(&rows);
    assert_eq!(r["dependencies"], json!([]));
    assert_eq!(r["episodes"].as_array().unwrap().len(), 3);
    let steps = &r["episodes"][0]["steps"];
    assert_eq!(steps[0]["resources"], json!(["r1"]));
    assert_eq!(steps[0]["service"], "db");
    assert_eq!(steps[1]["service"], "api");
    assert_eq!(steps[2]["service"], "lb");
    assert_eq!(r["untimed_errors"], 1);
}

#[test]
fn baselines_are_half_open_and_exclude_the_other_region() {
    let mut rows = vec![
        row(1, 0, "api", false),
        row(2, 1, "api", false),
        row(3, 86390, "api", false),
        row(4, 86399, "api", false),
        row(5, 86400, "api", true),
        row(6, 86401, "api", true),
        row(7, 86402, "api", true),
        row(8, 86410, "api", false),
    ];
    rows[6].region = "eu".into();
    let r = investigate(&rows);
    for c in &r["comparisons"].as_array().unwrap()[..2] {
        assert_eq!(c["during"]["requests"], 2);
        assert_eq!(c["before"]["requests"], 2);
        assert_eq!(c["delta_ms"], 180.);
        assert_eq!(c["delta_pp"], 100.);
        assert_eq!(c["changes"], json!(["error_rate", "p95"]));
    }
    assert_eq!(r["comparisons"][1]["reference"], "previous_day");
    assert_eq!(r["comparisons"][2]["changes"], json!([]));
    assert!(r["comparisons"][2]["delta_pp"].is_null());
}

#[test]
fn pattern_counts_distinguish_new_surge_and_missing_coverage() {
    let mut rows = vec![
        row(1, 1, "api", true),
        row(2, 10, "api", false),
        row(3, 11, "api", true),
        row(4, 12, "api", true),
        row(5, 20, "api", true),
    ];
    rows[4].message = "a different error".into();
    let r = investigate(&rows);
    let patterns = &r["patterns"];
    assert_eq!(patterns[0]["state"], "surge");
    assert_eq!(patterns[0]["current"], 2);
    assert_eq!(patterns[0]["previous"], 1);
    assert_eq!(patterns[0]["template"], "cannot fetch order <?> from <?>");
    assert_eq!(patterns[1]["state"], "new_in_window");
    let r = investigate(&rows[2..]);
    assert_eq!(r["patterns"][0]["state"], "insufficient");
}

#[test]
fn priority_is_explainable_and_resource_membership_is_deduplicated() {
    let mut rows = vec![
        row(1, 1, "api", false),
        row(2, 2, "api", true),
        row(3, 3, "api", true),
        row(4, 4, "db", true),
    ];
    rows[0].kind = "deploy_end".into();
    rows[0].status = None;
    rows[1].metadata = json!({"peer_service":"db"});
    let resource = ResourceRef {
        key: "r1".into(),
        id: "task-7".into(),
        ..Default::default()
    };
    for e in &mut rows[1..3] {
        e.resources = vec![resource.clone(), resource.clone()];
    }
    let r = investigate(&rows);
    assert_eq!(r["dependencies"][0]["basis"], "peer_service");
    let c = &r["ranking"][0];
    assert_eq!(c["score"], 8);
    assert_eq!(c["resource_key"], "r1");
    assert_eq!(c["requests"], 2);
    assert_eq!(c["reasons"].as_array().unwrap().len(), 5);
    assert_eq!(c["evidence"], json!([2, 3, 1, 4]));
    rows[3].tags.insert("env".into(), "staging".into());
    assert_eq!(investigate(&rows)["ranking"][0]["score"], 6);
}

#[test]
fn output_caps_are_explicit_and_deterministic() {
    let rows: Vec<_> = (1..=130)
        .map(|i| row(i, i as i64, &format!("service-{i}"), true))
        .collect();
    let r = investigate(&rows);
    assert_eq!(r["totals"]["ranking"], 130);
    assert_eq!(r["ranking"].as_array().unwrap().len(), 128);
    assert_eq!(r, investigate(&rows));
}
