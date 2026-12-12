use chrono::DateTime;
use incidentrail::{
    Event, ResourceRef,
    analysis::{AnalysisConfig, analyze},
};
use serde_json::{Value, json};

fn row(id: u64, second: i64, service: &str, code: u16) -> Event {
    let mut e = Event {
        id,
        utc: DateTime::from_timestamp(second, 0),
        source: "a".into(),
        service: service.into(),
        format: "jsonl".into(),
        kind: if code >= 400 { "http_error" } else { "request" }.into(),
        status: Some(code),
        latency_ms: Some(if code >= 400 { 200. } else { 10. }),
        ..Default::default()
    };
    e.tags.insert("env".into(), "prod".into());
    e
}
fn resource(kind: &str, key: &str) -> ResourceRef {
    ResourceRef {
        kind: kind.into(),
        key: key.into(),
        id: key.into(),
        role: "primary".into(),
        ..Default::default()
    }
}
fn stats(rows: &[Event]) -> Value {
    analyze(
        rows,
        &AnalysisConfig {
            min_requests: 2,
            moving_windows: 3,
            window_seconds: 10,
            proximity_seconds: 10,
            ..Default::default()
        },
    )
}
fn alb(id: u64, key: &str, failed: bool) -> Event {
    let mut e = row(id, id as i64, "checkout", if failed { 502 } else { 200 });
    e.format = "alb".into();
    e.metadata = json!({"target_status":if failed{"500"}else{"200"}});
    e.resources = vec![
        resource("alb", "lb"),
        resource("ecs_task", key),
        resource("ecs_task", key),
    ];
    e
}

#[test]
fn sparse_canary_is_reviewed_without_claiming_localization() {
    let mut rows = vec![alb(1, "canary", true), alb(2, "canary", true)];
    for i in 3..=6 {
        rows.push(alb(i, "stable", false))
    }
    let s = analyze(&rows, &AnalysisConfig::default());
    let c = &s["investigation"]["ranking"][0];
    assert_eq!(c["resource_key"], "canary");
    assert_eq!(c["attribution"]["role"], "small_sample");
    assert_eq!(c["attribution"]["confidence"], "limited");
    rows[0].metadata["target_status"] = json!("-");
    let s = analyze(&rows, &AnalysisConfig::default());
    assert_ne!(
        s["investigation"]["ranking"][0]["attribution"]["role"],
        "small_sample"
    );
}
#[test]
fn localizes_task_against_peers_and_preserves_blast_radius() {
    let rows = vec![
        alb(1, "t1", true),
        alb(2, "t2", false),
        alb(3, "t1", true),
        alb(4, "t2", false),
    ];
    let r = stats(&rows);
    let ranking = &r["investigation"]["ranking"];
    assert_eq!(ranking[0]["resource_key"], "t1");
    let a = &ranking[0]["attribution"];
    assert_eq!(a["role"], "localized");
    assert_eq!(a["confidence"], "strong");
    assert_eq!(a["peer_observations"], 2);
    assert_eq!(a["peer_pct"], 0.);
    assert_eq!(ranking[1]["attribution"]["role"], "impact");
    let impact = &r["diagnosis"]["areas"][0]["blast"];
    assert_eq!(impact["total_resources"], 3);
    assert_eq!(impact["resources"]["t1"]["errors"], 2);
    assert_eq!(impact["resources"]["lb"]["first_success"], 2);
    assert!(impact["resources"].get("t2").is_none());
}

#[test]
fn target_success_missing_status_and_separate_routes_limit_confidence() {
    let mut rows = vec![
        alb(1, "t1", true),
        alb(2, "t2", false),
        alb(3, "t1", true),
        alb(4, "t2", false),
    ];
    rows[0].metadata = json!({"target_status":200});
    rows[2].metadata = Value::Null;
    let r = stats(&rows);
    let task = r["investigation"]["ranking"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["resource_key"] == "t1")
        .unwrap();
    assert_eq!(task["attribution"]["confidence"], "limited");
    assert_eq!(task["attribution"]["counterexamples"], json!([1]));
    rows[0] = alb(1, "t1", true);
    rows[2] = alb(3, "t1", true);
    for e in &mut rows {
        e.resources.push(resource(
            "target_group",
            if e.status == Some(200) { "x" } else { "y" },
        ));
    }
    assert!(
        stats(&rows)["investigation"]["ranking"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["attribution"]["role"] != "localized")
    );
}

#[test]
fn request_dedup_preserves_unknowns_mixed_results_ids_and_scopes() {
    let mut rows = vec![
        row(1, 1, "api", 500),
        row(2, 2, "lb", 200),
        row(3, 3, "db", 500),
        row(4, 4, "api", 200),
        row(5, 5, "api", 500),
        row(6, 6, "api", 500),
    ];
    for e in &mut rows {
        e.trace_id = "same".into();
        e.request_id = "req".into();
    }
    rows[2].request_id.clear();
    rows[3].request_id = "-".into();
    rows[4].account = "elsewhere".into();
    rows[5].tags.insert("env".into(), "test".into());
    let result = stats(&rows);
    let areas = result["diagnosis"]["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 3);
    let r = &areas[0]["requests"];
    assert_eq!(r["members"], json!([[1, 2], [3], [4]]));
    assert_eq!(r["mixed"], 1);
    assert_eq!(r["requests"], 3);
    assert_eq!(r["failed"], 2);
    assert_eq!(r["unidentified"], 2);
    assert_eq!(r["identified"], 1);
    assert_eq!(result["requests"], 6);
    assert_eq!(areas[0]["coverage"]["request_id"]["pct"], 50.);
    assert_eq!(areas[0]["coverage"]["request_id"]["missing_example"], 3);
}

#[test]
fn separates_simultaneous_failures_and_links_cross_service_trace() {
    let mut rows = vec![
        row(1, 1, "api", 500),
        row(2, 1, "api", 500),
        row(3, 2, "db", 500),
        row(4, 4, "api", 500),
        row(5, 20, "db", 500),
        row(6, 21, "cache", 502),
    ];
    rows[0].resources.push(resource("ecs_task", "a"));
    rows[1].resources.push(resource("ecs_task", "b"));
    rows[3].resources.push(resource("ecs_task", "a"));
    rows[0].trace_id = "link".into();
    rows[2].trace_id = "link".into();
    rows[4].trace_id = "link".into();
    rows[5].utc = None;
    let r = stats(&rows);
    let groups = &r["diagnosis"]["areas"][0]["incidents"];
    assert_eq!(groups["total"], 3);
    assert_eq!(groups["untimed"], 1);
    assert_eq!(groups["items"][0]["ids"], json!([1, 3, 4]));
    assert_eq!(groups["items"][0]["links"]["trace_id"], json!([1, 3]));
    assert_eq!(groups["items"][0]["links"]["signature"], json!([1, 4]));
}

#[test]
fn robust_baseline_and_change_points_require_contiguous_observations() {
    let mut rows: Vec<_> = (0..10)
        .map(|i| row(i + 1, (i * 5) as i64, "api", if i < 6 { 200 } else { 500 }))
        .collect();
    let r = stats(&rows);
    let signals = r["diagnosis"]["areas"][0]["signals"].as_array().unwrap();
    let http = signals.iter().find(|s| s["metric"] == "http_pct").unwrap();
    assert_eq!(http["value"], 100.);
    assert_eq!(
        http["baseline"],
        json!({"mean":0.,"stddev":0.,"median":0.,"mad":0.})
    );
    assert_eq!(http["change_point"], true);
    assert_eq!(http["evidence"], json!([5, 7, 9]));
    rows[2].status = Some(500);
    rows[4].status = Some(500);
    rows[5].status = Some(500);
    let r = stats(&rows);
    let latest = r["diagnosis"]["areas"][0]["signals"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["metric"] == "http_pct")
        .unwrap();
    assert_eq!(latest["baseline"]["median"], 100.);
    assert!(latest["baseline"]["stddev"].as_f64().unwrap() > 0.);
    rows.drain(4..6);
    assert_eq!(stats(&rows)["diagnosis"]["areas"][0]["signals"], json!([]));
}

#[test]
fn normalizes_variable_values_but_separates_different_failures() {
    let mut rows: Vec<_> = (1..=3).map(|i| row(i, 1, "api", 500)).collect();
    for e in &mut rows {
        e.kind = "app_error".into();
        e.status = None;
        e.message = format!("cannot acquire connection {}", e.id);
    }
    rows[1].message = "permission denied".into();
    let r = stats(&rows);
    let groups = &r["diagnosis"]["areas"][0]["incidents"];
    assert_eq!(groups["total"], 2);
    assert_eq!(groups["items"][0]["ids"], json!([1, 3]));
    assert_eq!(groups["items"][1]["ids"], json!([2]));
}

#[test]
fn detects_bounded_and_open_log_gaps() {
    let mut rows: Vec<_> = [0, 1, 2, 3, 4, 20]
        .into_iter()
        .map(|s| row(s + 1, s as i64, "api", 200))
        .collect();
    let mut end = row(90, 50, "job", 200);
    end.source = "b".into();
    rows.push(end);
    let r = stats(&rows);
    let gaps = &r["diagnosis"]["areas"][0]["gaps"];
    assert_eq!(gaps[0]["open"], true);
    assert_eq!(gaps[0]["evidence"], json!([21, 90]));
    assert_eq!(gaps[1]["open"], false);
    assert_eq!(gaps[1]["gap_ms"], 16000);
    assert_eq!(gaps[1]["cadence_ms"], 1000.);
}

#[test]
fn estimates_signed_offsets_robustly_without_rewriting_times() {
    let mut rows = vec![];
    for (i, delay) in [2, 2, 8].into_iter().enumerate() {
        let mut a = row(i as u64 * 2 + 1, i as i64 * 10, "api", 200);
        a.trace_id = format!("trace-{i}");
        let mut b = a.clone();
        b.source = "b".into();
        b.id += 1;
        b.utc = DateTime::from_timestamp(i as i64 * 10 + delay, 0);
        rows.extend([a, b]);
    }
    let before = rows[1].utc;
    let r = stats(&rows);
    let offset = &r["diagnosis"]["areas"][0]["offsets"][0];
    assert_eq!(offset["median_ms"], 2000.);
    assert_eq!(offset["mad_ms"], 0.);
    assert_eq!(offset["matches"], 3);
    assert_eq!(offset["evidence"], json!([[1, 2], [3, 4], [5, 6]]));
    assert_eq!(before, rows[1].utc);
    rows[1].region = "other".into();
    assert_eq!(stats(&rows)["diagnosis"]["areas"][0]["offsets"], json!([]));
}
