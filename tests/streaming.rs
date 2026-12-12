use serde_json::Value;
use std::{fs, process::Command};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_incidentrail"))
}
#[test]
fn multi_pass_external_sort_and_tail() {
    let d = tempfile::tempdir().unwrap();
    let log = d.path().join("a.jsonl");
    let output = d.path().join("sorted.ndjson");
    let body = (0..40)
        .rev()
        .map(|i| {
            format!(
                "{{\"timestamp\":{},\"message\":\"password=hidden99\"}}\n",
                1700000000 + i / 2
            )
        })
        .collect::<String>();
    fs::write(&log, format!("{body}{{\"message\":\"untimed\"}}\n")).unwrap();
    let run = || {
        cli()
            .arg("sort")
            .arg(&log)
            .args(["--chunk-events", "2", "-o"])
            .arg(&output)
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    assert!(!run().status.success());
    let data = fs::read_to_string(&output).unwrap();
    assert!(!data.contains("hidden99"));
    let rows: Vec<Value> = data
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 41);
    assert!(rows[40]["utc"].is_null());
    assert_eq!(rows[0]["id"], 39);
    assert_eq!(rows[1]["id"], 40);
    for pair in rows[..40].windows(2) {
        assert!(pair[0]["utc"].as_str() <= pair[1]["utc"].as_str())
    }
    let r = cli()
        .arg("tail")
        .arg(&log)
        .args(["--from-start", "--limit", "2"])
        .output()
        .unwrap();
    assert!(r.status.success());
    let s = String::from_utf8(r.stdout).unwrap();
    assert!(!s.contains("hidden99"));
    assert_eq!(s.lines().count(), 2);
}
