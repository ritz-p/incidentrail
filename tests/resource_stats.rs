use incidentrail::{analyze_bytes, engine::Config};
#[test]
fn compare_siblings_without_multiplying_requests() {
    let mut cfg = Config::default();
    cfg.analysis.min_requests = 2;
    let lines=[("10.0.0.1",500),("10.0.0.2",200),("10.0.0.1",502),("10.0.0.2",200),("10.0.0.3",503)].map(|(ip,s)|format!(r#"https 2026-12-12T10:00:00Z app/demo/123 192.0.2.1:2 {ip}:80 0 0.030 0 {s} {s} 0 0 "GET / HTTP/1.1""#)).join("\n");
    let report = analyze_bytes("a.log", lines.as_bytes(), cfg, 100).unwrap();
    let stats = report.stats;
    assert_eq!(stats["requests"], 5);
    assert_eq!(stats["failed"], 3);
    let targets = stats["resource_stats"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["kind"] == "target")
        .collect::<Vec<_>>();
    assert_eq!(targets.len(), 3);
    assert_eq!(targets[0]["state"], "abnormal");
    assert_eq!(targets[0]["error_rate"], 100.);
    assert_eq!(targets[0]["evidence"], serde_json::json!([1, 3]));
    assert_eq!(targets[1]["state"], "observed");
    assert_eq!(targets[1]["p95"], 30.);
    assert_eq!(targets[2]["state"], "unknown");
}
#[test]
fn no_http_no_success_claim() {
    let r = analyze_bytes(
        "a.log",
        b"1700000010 resource=node error\n",
        Config::default(),
        10,
    )
    .unwrap();
    let row = &r.stats["resource_stats"][0];
    assert_eq!(row["state"], "unknown");
    assert!(row["error_rate"].is_null());
    assert_eq!(row["errors"], 1);
}
