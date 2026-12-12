use incidentrail::{analyze_bytes, engine::Config};
#[test]
fn targets_are_not_invented() {
    let line = r#"https 2026-01-01T00:00:00Z app/shop/123 192.0.2.1:123 10.0.0.42:8080 0 0.03 0 502 - 12 21 "GET / HTTP/1.1" "ua" - - arn:aws:elasticloadbalancing:us-west-2:123456789012:targetgroup/privategroup/abc"#;
    let report = analyze_bytes("x.log", line.as_bytes(), Config::default(), 10).unwrap();
    let e = &report.events[0];
    assert_eq!(e.resources.len(), 3);
    assert_eq!(e.metadata["target_status"], "-");
    assert_eq!(e.status, Some(502));
    assert_eq!(e.region, "us-west-2");
    let data = serde_json::to_string(e).unwrap();
    for value in ["privategroup", "10.0.0.42", "app/shop/123", "123456789012"] {
        assert!(!data.contains(value))
    }
    let report = analyze_bytes(
        "x.log",
        line.replace("10.0.0.42:8080", "-").as_bytes(),
        Config::default(),
        10,
    )
    .unwrap();
    assert!(
        !report.events[0]
            .resources
            .iter()
            .any(|r| r.kind == "target")
    );
}
#[test]
fn state_change_tracks_containers() {
    let line=br#"{"detail-type":"ECS Task State Change","time":"2026-01-01T00:00:00Z","detail":{"clusterArn":"privateCluster","taskArn":"secretTask","group":"service:privateApp","lastStatus":"STOPPED","containers":[{"containerArn":"secretContainer"}]}}"#;
    let report = analyze_bytes("ecs.json", line, Config::default(), 10).unwrap();
    let e = &report.events[0];
    assert_eq!(e.kind, "resource_stop");
    for kind in ["ecs_cluster", "ecs_task", "ecs_service", "container"] {
        assert!(e.resources.iter().any(|r| r.kind == kind))
    }
    let data = serde_json::to_string(e).unwrap();
    for value in [
        "secretTask",
        "privateApp",
        "privateCluster",
        "secretContainer",
    ] {
        assert!(!data.contains(value))
    }
}
