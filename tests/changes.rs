use incidentrail::{analysis::is_change, analyze_bytes, export};
const PLAN: &str = include_str!("../examples/changes/plan.json");
const RUN: &str = include_str!("../examples/changes/actions.json");
fn analyze(s: &str) -> incidentrail::engine::Report {
    analyze_bytes("a.json", s.as_bytes(), Default::default(), 30).unwrap()
}
#[test]
fn plans_are_not_automatically_applied() {
    let r = analyze(PLAN);
    let e = &r.events[0];
    assert!(!is_change(e));
    assert_eq!(
        e.metadata["fields"],
        serde_json::json!(["desired_count", "id", "secret"])
    );
    let mut plan: serde_json::Value = serde_json::from_str(PLAN).unwrap();
    plan["applied_at"] = "2026-01-01T12:01:00Z".into();
    assert!(is_change(&analyze(&plan.to_string()).events[0]));
}
#[test]
fn deploy_workflows_link_exact_revisions() {
    let r = analyze(RUN);
    assert_eq!(r.events.len(), 2);
    let end = &r.events[1];
    assert_eq!(end.kind, "deploy_end");
    assert_eq!(end.metadata["pull_requests"][0], 24);
    assert_eq!(end.metadata["files"].as_array().unwrap().len(), 1);
    let mut run: serde_json::Value = serde_json::from_str(RUN).unwrap();
    run["deployment_workflows"] = serde_json::json!([]);
    run["commits"][0]["sha"] = "deadbeef".into();
    let other = analyze(&run.to_string());
    assert!(!is_change(&other.events[1]));
    assert_eq!(other.events[1].metadata["files"], serde_json::json!([]));
}
#[test]
fn input_values_and_patches_are_never_copied() {
    for input in [PLAN, RUN] {
        for fmt in [
            "json",
            "html",
            "markdown",
            "timeline",
            "csv",
            "svg",
            "postmortem",
        ] {
            assert!(
                !export::render(&analyze(input), fmt)
                    .unwrap()
                    .contains("never-include-")
            );
        }
    }
}
