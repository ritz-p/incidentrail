use chrono::DateTime;
use incidentrail::{
    Event,
    analysis::{AnalysisConfig, analyze},
};
use serde_json::json;

fn row(id: u64, env: &str, account: &str, trace: &str, request: &str) -> Event {
    let mut e = Event {
        id,
        service: format!("service-{id}"),
        account: account.into(),
        trace_id: trace.into(),
        request_id: request.into(),
        utc: DateTime::from_timestamp(id as i64, 0),
        ..Default::default()
    };
    e.tags.insert("env".into(), env.into());
    e
}

#[test]
fn lookup_keeps_typed_ids_and_scope_separate() {
    let mut rows = vec![
        row(1, "prod", "A", "t", "shared"),
        row(2, "dev", "A", "t", "shared"),
        row(3, "prod", "B", "t", "shared"),
        row(4, "prod", "A", "shared", ""),
        row(5, "prod", "", "t", "shared"),
        row(6, "prod", "A", "t", "shared"),
    ];
    rows[5].utc = None;
    rows[5].status = Some(503);
    let s = analyze(&rows, &AnalysisConfig::default());
    let groups = s["traces"].as_array().unwrap();
    assert_eq!(groups.len(), 9);
    assert_eq!(
        groups[0],
        json!({"field":"request_id","id":"shared","env":"prod","account":"A","ids":[1,6],"errors":1})
    );
    assert_eq!(groups[1]["field"], "trace_id");
    assert_eq!(groups[1]["ids"], json!([1, 6]));
    assert_eq!(
        s["links"],
        json!([{"a":1,"b":6,"kind":"confirmed","reason":"request_id"}])
    );
}

#[test]
fn placeholder_ids_are_not_evidence() {
    let rows = vec![
        row(1, "", "", "-", "unknown"),
        row(2, "", "", "0", "N/A"),
        row(3, "", "", "0000000000000000", "?"),
    ];
    let s = analyze(&rows, &AnalysisConfig::default());
    assert_eq!(s["traces"], json!([]));
    assert_eq!(s["links"], json!([]));
}
