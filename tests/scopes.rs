use incidentrail::{
    analyze_bytes,
    engine::{Engine, Select},
};
const SAMPLE: &str = include_str!("../examples/scopes/bridge.jsonl");
#[test]
fn exact_parent_and_environment_required() {
    let r = analyze_bytes("bridge.jsonl", SAMPLE.as_bytes(), Default::default(), 50).unwrap();
    let s = &r.stats["scopes"];
    assert_eq!(s["groups"].as_array().unwrap().len(), 3);
    assert_eq!(s["total_handoffs"], 1);
    assert_eq!(s["handoffs"][0]["child"], 2);
    assert_eq!(r.stats["traces"].as_array().unwrap().len(), 3);
    assert!(!s.to_string().contains("111122223333"));
    let extra = SAMPLE
        .lines()
        .next()
        .unwrap()
        .replace("us-west-2", "us-west-1");
    let data = format!("{SAMPLE}\n{extra}\n");
    let r = analyze_bytes("a.jsonl", data.as_bytes(), Default::default(), 50).unwrap();
    assert_eq!(r.stats["scopes"]["total_handoffs"], 0);
    assert_eq!(r.stats["scopes"]["ambiguous"], 1)
}
#[test]
fn filters_match_before_aliases() {
    let mut engine = Engine::new(
        Default::default(),
        Select {
            account: "444455556666".into(),
            region: "us-east-1".into(),
            env: "production".into(),
            ..Default::default()
        },
        50,
        false,
    )
    .unwrap();
    engine.ingest(SAMPLE.as_bytes(), "a.jsonl", "").unwrap();
    assert_eq!(engine.report.events.len(), 1);
    assert_eq!(engine.report.events[0].service, "payments")
}
