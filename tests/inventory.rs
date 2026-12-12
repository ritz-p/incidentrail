use incidentrail::{analyze_bytes, engine::Config};
use serde_json::json;
use std::{
    fs,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

const GROUP: &str = "arn:aws:elasticloadbalancing:us-west-2:123456789012:targetgroup/checkout/abc";
const LB: &str = "arn:aws:elasticloadbalancing:us-west-2:123456789012:loadbalancer/app/shop/xyz";
const CANARY: &str = "PRIVATE_CANARY_9z";

fn fixture() -> TempDir {
    let dir = tempdir().unwrap();
    let write =
        |name: &str, v: serde_json::Value| fs::write(dir.path().join(name), v.to_string()).unwrap();
    write(
        "groups.json",
        json!({"TargetGroups":[{"TargetGroupArn":GROUP,"VpcId":"vpc-a","TargetType":"ip","LoadBalancerArns":[LB]}]}),
    );
    write(
        "alb.json",
        json!({"LoadBalancers":[{"LoadBalancerArn":LB,"VpcId":"vpc-a"}]}),
    );
    write(
        "health.json",
        json!({"TargetHealthDescriptions":[
            {"Target":{"Id":"10.0.0.2","Port":8080},"TargetHealth":{"State":"unhealthy"}},
            {"Target":{"Id":"10.0.0.3","Port":80}}
        ]}),
    );
    write(
        "enis.json",
        json!({"NetworkInterfaces":[
            {"NetworkInterfaceId":"eni-other","VpcId":"vpc-b","OwnerId":"123456789012","PrivateIpAddress":"10.0.0.2"},
            {"NetworkInterfaceId":"eni-demo","VpcId":"vpc-a","OwnerId":"123456789012","PrivateIpAddresses":[{"PrivateIpAddress":"10.0.0.2"}]}
        ]}),
    );
    let task = |id: &str, start: &str, stop: &str| {
        json!({
            "taskArn":format!("arn:aws:ecs:us-west-2:123456789012:task/shop/{id}"),
            "startedAt":start,"stoppedAt":stop,"group":"service:checkout",
            "overrides":{"containerOverrides":[{"environment":[{"name":"TOKEN","value":CANARY}]}]},
            "attachments":[{"type":"ElasticNetworkInterface","details":[
                {"name":"networkInterfaceId","value":"eni-demo"},
                {"name":"privateIPv4Address","value":"10.0.0.2"}
            ]}]
        })
    };
    write(
        "tasks.json",
        json!({"tasks":[
            task("old","2025-12-31T20:00:00Z","2026-01-01T00:30:00Z"),
            task("new","2026-01-01T00:30:00Z","2026-01-01T02:00:00Z")
        ]}),
    );
    fs::write(
        dir.path().join("manifest.toml"),
        format!(
            r#"[[snapshots]]
target_group="{GROUP}"
valid_from="2026-01-01T00:00:00Z"
valid_to="2026-01-01T01:00:00Z"
target_groups="groups.json"
load_balancers="alb.json"
target_health="health.json"
network_interfaces="enis.json"
tasks="tasks.json"
environment="demo"
"#
        ),
    )
    .unwrap();
    dir
}

fn invoke(dir: &TempDir, output: &str) -> Output {
    let result = Command::new(env!("CARGO_BIN_EXE_incidentrail"))
        .current_dir(dir.path())
        .args(["inventory", "manifest.toml", "--output", output])
        .output()
        .unwrap();
    assert!(result.stdout.is_empty());
    let err = String::from_utf8_lossy(&result.stderr);
    for secret in [CANARY, "eni-demo", "123456789012", "10.0.0.2", "checkout"] {
        assert!(!err.contains(secret));
    }
    result
}

#[test]
fn lifecycle_clips_to_snapshot_and_resolves_reuse() {
    let dir = fixture();
    let result = invoke(&dir, "out.toml");
    assert!(result.status.success(), "{:?}", result.stderr);
    assert!(String::from_utf8_lossy(&result.stderr).contains("1 unmatched"));
    let path = dir.path().join("out.toml");
    let raw = fs::read_to_string(&path).unwrap();
    assert!(!raw.contains(CANARY));
    assert!(raw.contains(
        "snapshot=1 target_groups=1 load_balancers=1 target_health=1 network_interfaces=2 tasks=2"
    ));
    let cfg: Config = toml::from_str(&raw).unwrap();
    assert_eq!(cfg.resources.len(), 2);
    assert!(cfg.resources[0].id.ends_with("/old"));
    assert!(cfg.resources[1].id.ends_with("/new"));
    let logs=["00:00:00","00:29:59","00:30:00","01:00:00"].map(|t|format!(r#"https 2026-01-01T{t}Z app/shop/xyz 192.0.2.2:80 10.0.0.2:8080 0 0.02 0 502 - 0 0 "GET / HTTP/1.1" "ua" - - {GROUP}"#)).join("\n");
    let r = analyze_bytes("alb.log", logs.as_bytes(), cfg, 10).unwrap();
    assert_eq!(r.events[0].task_id, r.events[1].task_id);
    assert_ne!(r.events[1].task_id, r.events[2].task_id);
    assert_eq!(r.events[2].binding_status, "explicit");
    assert_eq!(r.events[3].binding_status, "no_match");
    let masked = serde_json::to_string(&r).unwrap();
    for s in [CANARY, "123456789012", "/new", "/old", "10.0.0.2"] {
        assert!(!masked.contains(s));
    }
    assert!(!invoke(&dir, "out.toml").status.success());
    assert_eq!(fs::read_to_string(path).unwrap(), raw);
    assert!(!invoke(&dir, "-").status.success());
}

#[test]
fn ambiguous_or_incomplete_evidence_never_creates_output() {
    for (file, key, value) in [
        (
            "tasks.json",
            "\"startedAt\":\"2026-01-01T00:30:00Z",
            "\"startedAt\":\"2026-01-01T00:29:00Z",
        ),
        ("enis.json", "vpc-b", "vpc-a"),
        ("alb.json", "vpc-a", "vpc-c"),
        ("tasks.json", "us-west-2", "us-east-1"),
        ("tasks.json", "10.0.0.2", "10.0.0.4"),
        (
            "health.json",
            "{\"TargetHealthDescriptions\"",
            "{\"NextMarker\":\"x\",\"TargetHealthDescriptions\"",
        ),
        ("manifest.toml", "tasks.json", "../tasks.json"),
    ] {
        let dir = fixture();
        let path = dir.path().join(file);
        let old = fs::read_to_string(&path).unwrap();
        assert!(old.contains(key));
        fs::write(path, old.replace(key, value)).unwrap();
        assert!(!invoke(&dir, "out.toml").status.success(), "{file}: {key}");
        assert!(!dir.path().join("out.toml").exists());
    }
}

#[test]
fn eni_only_mode_is_explicit() {
    let dir = fixture();
    let path = dir.path().join("manifest.toml");
    let old = fs::read_to_string(&path).unwrap();
    fs::write(path, old.replace("tasks=\"tasks.json\"", "")).unwrap();
    assert!(invoke(&dir, "out.toml").status.success());
    let raw = fs::read_to_string(dir.path().join("out.toml")).unwrap();
    let cfg: Config = toml::from_str(&raw).unwrap();
    assert_eq!(cfg.resources[0].kind, "eni");
    assert_eq!(cfg.resources[0].id, "eni-demo");
}
