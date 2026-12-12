use chrono::DateTime;
use incidentrail::{
    Event,
    analysis::{AnalysisConfig, analyze},
    engine::Report,
    export::render,
};

#[test]
fn hypotheses_include_escaped_evidence_and_scoped_counterexamples() {
    let row = |id: u64, status: u16| Event {
        id,
        utc: DateTime::from_timestamp(id as i64, 0),
        service: "shop".into(),
        status: Some(status),
        source: "file".into(),
        line: id,
        format: "jsonl".into(),
        message: "error | <script>\n## injection".into(),
        ..Default::default()
    };
    let mut rows = vec![row(1, 200), row(2, 500), row(3, 503), row(4, 200)];
    rows[0].account = "other".into();
    let stats = analyze(&rows, &AnalysisConfig::default());
    let r = Report {
        events: rows,
        stats,
        masked: true,
        truncated: true,
        ..Default::default()
    };
    let md = render(&r, "postmortem").unwrap();
    assert!(md.contains("保持上限"));
    assert!(md.contains("リソース未特定"));
    assert!(md.contains("発生　") && md.contains("（#2）"));
    assert!(md.contains("HTTP 2xx の記録があります（#4）"));
    assert!(!md.contains("#1"));
    for n in 2..=4 {
        assert!(md.contains(&format!("| #{n} |")));
        assert!(md.contains(&format!("file:{n}")));
    }
    assert!(md.contains(r"error \| &lt;script&gt;"));
    assert!(!md.contains("<script>") && !md.contains("\n## injection"));
    assert!(md.contains("| 対策 | 担当 | 期限 |"));
}

#[test]
fn unknown_times_and_limited_evidence_are_visible() {
    let rows = vec![Event {
        id: 9,
        service: "api".into(),
        kind: "timeout".into(),
        ..Default::default()
    }];
    let stats = analyze(&rows, &AnalysisConfig::default());
    let r = Report {
        events: rows,
        stats,
        ..Default::default()
    };
    let md = render(&r, "postmortem").unwrap();
    assert!(md.contains("| #9 | 時刻不明 |"));
    assert!(md.contains("未マスキング"));
    assert!(md.contains("根拠不足"));
    assert!(md.contains("復旧確認　不明"));
    let md = render(&Report::default(), "postmortem").unwrap();
    assert!(md.contains("引用可能な根拠イベントはありません"));
    assert!(md.contains("順位を付けられません"));
}

#[test]
fn default_masking_precedes_quotations() {
    let report = incidentrail::analyze_bytes(
        "synthetic.log",
        b"1700000000 service=api status=503 peer=192.0.2.9\n",
        Default::default(),
        10,
    )
    .unwrap();
    let md = render(&report, "postmortem").unwrap();
    assert!(!md.contains("192.0.2.9"));
    assert!(md.contains("F001:1"));
    assert!(!md.contains("未マスキング"));
}
