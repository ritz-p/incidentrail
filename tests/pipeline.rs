use incidentrail::{
    Event,
    engine::{Config, Engine, Select, sort},
    export,
};
use proptest::prelude::*;
use std::{fs, process::Command};
use tempfile::tempdir;
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_incidentrail"))
}
fn new() -> Engine {
    Engine::new(Config::default(), Select::default(), 100, false).unwrap()
}

#[test]
fn protected_outputs() {
    let mut engine = new();
    let input=serde_json::json!({"timestamp":"2026-12-12T00:00:00Z","service":"app","resource":"sensitive-lambda","account":"123456789012","message":"=cmd </script><img src=x> 10.0.0.1 10.0.0.1 [2001:db8::1] person@foo.test https://private.example/v1?q=SECRETKEY user=hideuser Authorization: Bearer abcdef","metadata":{"Token":"danger","Cookie":"hidecookie","arn":"arn:aws:s3:::secretbucket"}}).to_string();
    engine
        .ingest(input.as_bytes(), "sensitive.log", "json")
        .unwrap();
    engine
        .ingest(
            &b"timestamp,message,token\n1712345678,hello,hiddencsv\n"[..],
            "log.csv",
            "",
        )
        .unwrap();
    let r = engine.finish(false, false);
    assert_eq!(r.events.len(), 2);
    assert_eq!(r.events[1].message.matches("IP_001").count(), 2);
    for f in ["html", "json", "markdown", "csv", "svg", "timeline"] {
        let s = export::render(&r, f).unwrap();
        for private in [
            "hiddencsv",
            "sensitive-lambda",
            "sensitive.log",
            "abcdef",
            "10.0.0.1",
            "person@",
            "secretbucket",
            "private.example",
            "123456789012",
            "SECRETKEY",
            "hideuser",
            "db8::1",
            "hidecookie",
            "danger",
        ] {
            assert!(!s.contains(private), "{f} leaked {private}")
        }
        if f == "html" {
            assert!(!s.contains("</script><img"));
            assert!(s.contains("connect-src 'none'"));
            assert!(!s.contains("<script src"));
        }
        if f == "csv" {
            assert!(s.contains("'=cmd"))
        }
        if f == "markdown" {
            assert!(s.contains("## 確認された原因") && s.contains("F001:1") && !s.contains("<img"))
        }
    }
}
#[test]
fn custom_rules_and_timeline_snapshot() {
    let mut cfg: Config = toml::from_str(include_str!("../incidentrail.example.toml")).unwrap();
    cfg.mask.push("private".into());
    let mut eng = Engine::new(cfg, Select::default(), 50, false).unwrap();
    eng.ingest(
        &b"2026-12-13 00:00:02 service=checkout backend deadline private\n"[..],
        "legacy.log",
        "",
    )
    .unwrap();
    eng.ingest(
        &b"2026-12-12T14:59:59Z ok\n2026-12-12T14:59:59Z ok\n"[..],
        "extra.log",
        "",
    )
    .unwrap();
    let r = eng.finish(true, false);
    assert_eq!(r.duplicates, 1);
    assert_eq!(
        export::render(&r, "timeline").unwrap(),
        include_str!("snapshots/timeline.txt").replace("\r\n", "\n")
    );
}
#[test]
fn cli_pipeline_and_truth() {
    let t = tempdir().unwrap();
    let run = |args: &[&str]| cli().current_dir(t.path()).args(args).output().unwrap();
    for args in [
        vec!["init"],
        vec!["sample"],
        vec!["validate", "sample/logs"],
        vec!["inspect", "sample/logs"],
        vec![
            "analyze",
            "sample/logs",
            "--format",
            "html,json,markdown,svg,csv",
            "--config",
            "sample/report.toml",
        ],
    ] {
        let x = run(&args);
        assert!(
            x.status.success(),
            "{:?}: {}",
            args,
            String::from_utf8_lossy(&x.stderr)
        );
    }
    let read = |s: &str| fs::read(t.path().join(s)).unwrap();
    let json = |s: &str| serde_json::from_slice::<serde_json::Value>(&read(s)).unwrap();
    let r = json("report.json");
    let truth = json("sample/expected.json");
    for k in ["requests", "failed", "success"] {
        assert_eq!(r["stats"][k], truth[k])
    }
    assert_eq!(r["unknown"], 0);
    assert_eq!(r["failed"], 0);
    assert_eq!(
        r["events"].as_array().unwrap().len(),
        truth["timeline"].as_array().unwrap().len()
    );
    for (a, b) in r["events"]
        .as_array()
        .unwrap()
        .iter()
        .zip(truth["timeline"].as_array().unwrap())
    {
        assert_eq!(a["utc"], b[0])
    }
    let html = read("report.html");
    assert_eq!(
        run(&[
            "analyze",
            "sample/logs",
            "--config",
            "sample/report.toml",
            "-o",
            "-"
        ])
        .stdout,
        html
    );
    let path = "sample/logs/alb.log";
    let original = read(path);
    assert!(
        !run(&["analyze", path, "--format", "html", "-o", path])
            .status
            .success()
    );
    assert_eq!(original, read(path));
    let errors = run(&[
        "timeline",
        "sample/logs",
        "--errors",
        "--service",
        "ALB",
        "--timezone",
        "Asia/Tokyo",
        "--from",
        "2026-12-13 02:00:00",
        "--to",
        "2026-12-13 02:06:00",
    ]);
    assert_eq!(
        String::from_utf8(errors.stdout).unwrap().lines().count(),
        truth["failed"].as_u64().unwrap() as usize
    );
    fs::write(t.path().join("bad.jsonl"), "{not JSON}").unwrap();
    assert_eq!(run(&["validate", "bad.jsonl"]).status.code(), Some(3));
}
#[test]
fn retention_is_explicit() {
    let mut e = Engine::new(Config::default(), Select::default(), 2, false).unwrap();
    e.ingest(
        &b"1 status=200\n2 status=500\n3 status=501\n"[..],
        "a.log",
        "",
    )
    .unwrap();
    let r = e.finish(false, false);
    assert!(r.truncated);
    assert_eq!(
        (r.events.len(), r.observed_requests, r.observed_failures),
        (2, 3, 2)
    )
}
proptest! {
 #[test]
 fn order_is_stable(seconds in prop::collection::vec(0i64..100,0..300)){
    let mut events=seconds.into_iter().enumerate().map(|(i,t)|Event{id:i as u64,utc:chrono::DateTime::from_timestamp(t,0),..Event::default()}).collect::<Vec<_>>();
    events.reverse();sort(&mut events);
    prop_assert!(events.windows(2).all(|w|(w[0].utc,w[0].id)<(w[1].utc,w[1].id)));
 }
}
#[test]
#[ignore = "opt-in streaming benchmark"]
fn scale() {
    let t = tempdir().unwrap();
    let now = std::time::Instant::now();
    assert!(
        cli()
            .current_dir(t.path())
            .args(["sample", "data", "--rows", "100000"])
            .status()
            .unwrap()
            .success()
    );
    let mut e = Engine::new(Config::default(), Select::default(), 1000, false).unwrap();
    e.ingest(
        fs::File::open(t.path().join("data/benchmark.log")).unwrap(),
        "benchmark.log",
        "",
    )
    .unwrap();
    let r = e.finish(false, true);
    assert_eq!(
        (r.total, r.observed_failures, r.events.len()),
        (100000, 1000, 1000)
    );
    println!("100k elapsed {:?}", now.elapsed())
}
