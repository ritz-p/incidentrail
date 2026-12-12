use incidentrail::{analyze_bytes, engine::Config};
fn run(extra: &str) -> incidentrail::engine::Report {
    let config = format!(
        r#"[[resources]]
ip="10.0.0.42"
port=8080
id="old-backend"
valid_to="2026-01-01T00:00:00Z"
[[resources]]
ip="10.0.0.42"
port=8080
id="new-backend"
name="shop"
environment="production"
version="v2"
valid_from="2026-01-01T00:00:00Z"
{extra}"#
    );
    let cfg: Config = toml::from_str(&config).unwrap();
    let input=["2025-12-31T23:59:59Z","2026-01-01T00:00:00Z","bad"].map(|t|format!(r#"https {t} app/shop/a 192.0.2.2:88 10.0.0.42:8080 0 0.2 0 502 - 0 0 "GET / HTTP/1.1""#)).join("\n");
    analyze_bytes("alb.log", input.as_bytes(), cfg, 10).unwrap()
}
#[test]
fn time_bounded_bindings() {
    let r = run("");
    assert_ne!(r.events[0].task_id, r.events[1].task_id);
    assert_eq!(r.events[1].binding_status, "explicit");
    assert_eq!(r.events[1].tags["version"], "v2");
    assert_eq!(r.events[2].binding_status, "unknown_time");
    let json = serde_json::to_string(&r).unwrap();
    assert!(!json.contains("new-backend") && !json.contains("old-backend"));
}
#[test]
fn overlapping_or_wrong_scope_does_not_resolve() {
    let r = run("[[resources]]\nip=\"10.0.0.42\"\nport=8080\nid=\"overlap\"");
    assert!(r.events[1].task_id.is_empty());
    assert_eq!(r.events[1].binding_status, "ambiguous");
    let r = run("region=\"other\"");
    assert_eq!(r.events[1].binding_status, "no_match");
    assert!(r.events[1].task_id.is_empty());
}
