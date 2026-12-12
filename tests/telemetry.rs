use incidentrail::{analyze_bytes, engine::Config};
#[test]
fn otlp_signals_keep_context() {
    let r = analyze_bytes(
        "a.json",
        include_bytes!("../examples/telemetry/signals.json"),
        Config::default(),
        10,
    )
    .unwrap();
    assert_eq!((r.total, r.failed, r.unknown), (4, 0, 0));
    assert_eq!(r.events[1].latency_ms, Some(123.0));
    assert_eq!(r.events[1].metadata["peer_service"], "database");
    assert_eq!(r.events[0].severity, "error");
    assert_eq!(r.events[2].tags["env"], "production");
    assert_eq!(r.events[2].metadata["value"], 68.5);
    assert_eq!(r.stats["traces"][0]["ids"].as_array().unwrap().len(), 2);
    assert_eq!(r.observed_requests, 0);
}
#[test]
fn sample_series() {
    for data in [
        include_str!("../examples/telemetry/matrix.json"),
        include_str!("../examples/telemetry/cloud.json"),
    ] {
        let r = analyze_bytes("a.json", data.as_bytes(), Config::default(), 10).unwrap();
        assert_eq!(
            (r.total, r.failed, r.unknown, r.observed_requests),
            (2, 0, 0, 0)
        );
        assert_eq!(r.events[1].kind, "metric")
    }
    let bad = br#"{"MetricDataResults":[{"Label":"latency","Timestamps":[1],"Values":[]}]}"#;
    assert_eq!(
        analyze_bytes("a.json", bad, Config::default(), 10)
            .unwrap()
            .failed,
        1
    );
}
