use incidentrail::{
    analyze_bytes,
    engine::{Config, Engine, Select},
};
#[test]
fn one_observation_multiple_resources() {
    let input=br#"{"timestamp":1700000000,"resource":"secret-db","task_id":"secret-worker","container_id":"secret-container","status":500}"#;
    let report = analyze_bytes("a.json", input, Config::default(), 10).unwrap();
    assert_eq!(report.events[0].resources.len(), 3);
    assert_eq!(report.stats["requests"], 1);
    for format in ["json", "html", "markdown", "svg", "csv", "timeline"] {
        assert!(
            !incidentrail::export::render(&report, format)
                .unwrap()
                .contains("secret-"),
            "{format}"
        );
    }
}
#[test]
fn resources_are_scoped_and_filterable() {
    let mut engine = Engine::new(
        Config::default(),
        Select {
            resource: "one".into(),
            ..Default::default()
        },
        10,
        true,
    )
    .unwrap();
    let input = br#"{"timestamp":1700000000,"task_id":"one","region":"us-east-1"}
{"timestamp":1700000001,"task_id":"one","region":"us-east-1"}
{"timestamp":1700000002,"task_id":"one","region":"us-west-2"}
{"timestamp":1700000003,"task_id":"two"}"#;
    engine.ingest(&input[..], "a.jsonl", "").unwrap();
    let e = engine.finish(false, false).events;
    assert_eq!(e.len(), 3);
    assert_eq!(e[0].resources[0].key, e[1].resources[0].key);
    assert_ne!(e[0].resources[0].key, e[2].resources[0].key);
}
