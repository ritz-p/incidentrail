use chrono::DateTime;
use incidentrail::{
    Event,
    analysis::{AnalysisConfig, analyze},
};
use serde_json::json;

fn row(id: u64, t: i64, version: &str, status: u16, latency: f64) -> Event {
    let mut e = Event {
        id,
        utc: DateTime::from_timestamp(t, 0),
        service: "api".into(),
        status: (status != 0).then_some(status),
        latency_ms: Some(latency),
        format: "jsonl".into(),
        ..Default::default()
    };
    e.tags.insert("env".into(), "prod".into());
    if !version.is_empty() {
        e.tags.insert("version".into(), version.into());
    }
    e
}

#[test]
fn changes_use_half_open_scoped_windows_without_assigning_versions() {
    let mut rows = vec![
        row(1, 89, "v1", 200, 11.0),
        row(2, 90, "v1", 200, 10.0),
        row(3, 93, "v2", 502, 222.0),
        row(4, 96, "v2", 502, 222.0),
        row(5, 98, "v2", 502, 222.0),
        row(6, 99, "v2", 502, 222.0),
        row(7, 100, "v2", 0, 0.0),
        row(8, 100, "v2", 500, 590.0),
        row(9, 105, "", 200, 23.0),
        row(10, 110, "v1", 200, 15.0),
        row(11, 120, "v2", 200, 19.0),
    ];
    rows[2].tags.insert("env".into(), "stage".into());
    rows[3].service = "other".into();
    rows[4].region = "ap-south-1".into();
    rows[5].account = "other".into();
    rows[6].kind = "deploy_end".into();
    rows[6].service = "CI".into();
    rows[6].tags.insert("service".into(), "api".into());
    rows[10].utc = None;
    let cfg = AnalysisConfig {
        window_seconds: 10,
        ..Default::default()
    };
    let r = analyze(&rows, &cfg);
    let d = &r["versions"]["deployments"][0];
    assert_eq!(d["before"]["requests"], 1);
    assert_eq!(d["before"]["evidence"], json!([2]));
    assert_eq!(d["after"]["requests"], 2);
    assert_eq!(d["after"]["p95_ms"], 590.0);
    assert_eq!(d["delta_pp"], 50.0);
    let groups = r["versions"]["groups"].as_array().unwrap();
    let prod = groups
        .iter()
        .filter(|x| {
            x["service"] == "api" && x["env"] == "prod" && x["account"] == "" && x["region"] == ""
        })
        .collect::<Vec<_>>();
    assert_eq!(prod.len(), 3);
    assert!(prod[0]["version"].is_null());
    assert_eq!(prod[0]["metrics"]["evidence"], json!([9]));
    assert_eq!(prod[2]["metrics"]["requests"], 2);
    assert_eq!(prod[2]["metrics"]["error_rate"], 50.0);
}

#[test]
fn absent_observations_remain_unknown_and_layers_are_separate() {
    let mut change = row(1, 0, "", 0, 0.0);
    change.kind = "rollback".into();
    let rows = vec![
        change.clone(),
        row(2, 1, "v2", 200, 1.0),
        Event {
            format: "alb".into(),
            ..row(3, 2, "v2", 500, 2.0)
        },
    ];
    let r = analyze(&rows, &AnalysisConfig::default());
    let d = r["versions"]["deployments"].as_array().unwrap();
    assert_eq!(d.len(), 2);
    for comparison in d {
        assert!(comparison["before"]["error_rate"].is_null());
        assert!(comparison["before"]["p95_ms"].is_null());
        assert!(comparison["delta_pp"].is_null());
        assert_eq!(comparison["after"]["requests"], 1);
    }
    let r = analyze(&[change], &AnalysisConfig::default());
    assert_eq!(r["versions"]["deployments"][0]["after"]["requests"], 0)
}
