use incidentrail::{analyze_bytes, engine::Config, export};

#[test]
fn custom_parser_and_redaction_are_applied_before_export() {
    let cfg: Config = toml::from_str(
        r#"
mask_keys = ["tenantPin"]
mask_patterns = ['REF-\d+']
[[files]]
suffix = ".pipe"
parser = '^(?P<timestamp>\S+)\|(?P<service>\w+)\|(?P<status>\d+)\|(?P<message>.*)$'
"#,
    )
    .unwrap();
    let r = analyze_bytes(
        "custom.pipe",
        b"1700000000|orders|503|REF-123 tenantPin=hidepin\nbad\n",
        cfg,
        5,
    )
    .unwrap();
    assert_eq!((r.failed, r.total), (1, 1));
    assert_eq!(r.issues[0].line, 2);
    let e = &r.events[0];
    assert_eq!(e.service, "orders");
    assert_eq!(e.status, Some(503));
    assert!(e.utc.is_some());
    for fmt in ["html", "json", "markdown", "svg", "csv", "timeline"] {
        let out = export::render(&r, fmt).unwrap();
        assert!(
            !out.contains("hidepin") && !out.contains("REF-123"),
            "{fmt}"
        );
    }
}
#[test]
fn nested_secrets_and_invalid_rules() {
    let cfg: Config = toml::from_str("mask_keys=['tenantPin']").unwrap();
    let r=analyze_bytes("custom.json",br#"{"timestamp":1700000000,"message":"db://test:sentinel1@localhost","metadata":{"tenantPin":["sentinel2"],"privateKey":"sentinel3"}}"#,cfg,1).unwrap();
    assert!(!export::render(&r, "json").unwrap().contains("sentinel"));
    for invalid in [
        "mask_patterns=['[']",
        "mask_patterns=['.*']",
        "[[files]]\nsuffix='x'\nparser='(.+)'",
    ] {
        assert!(analyze_bytes("x", b"", toml::from_str(invalid).unwrap(), 1).is_err())
    }
}
