//! Synthetic data only. The analyzer never reads the answer key.
use chrono::{DateTime, Duration, Utc};
use serde_json::json;
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::Path,
};

const CASES: [(&str, &str, &str, &str, &str); 20] = [
    (
        "ECS デプロイ後のヘルスチェック失敗",
        "ECS",
        "ヘルスチェックのパスが旧設定のまま",
        "unhealthy target: health check failed on /ready",
        "Restore health check path",
    ),
    (
        "Redis 接続タイムアウト",
        "Redis",
        "接続上限到達",
        "Redis connection timeout",
        "Increase connection capacity",
    ),
    (
        "RDS 接続プール枯渇",
        "RDS",
        "接続の解放漏れ",
        "pool exhausted: acquisition timeout",
        "Recycle connection pool",
    ),
    (
        "Lambda タイムアウト",
        "Lambda",
        "外部処理が関数の制限時間を超過",
        "Task timed out after 3.00 seconds",
        "Reduce batch size",
    ),
    (
        "Lambda 同時実行数不足",
        "Lambda",
        "予約同時実行数の不足",
        "TooManyRequestsException: concurrency limit",
        "Raise reserved concurrency",
    ),
    (
        "ALB ターゲットの部分異常",
        "Target",
        "一台のプロセス停止",
        "unhealthy target: connection refused",
        "Replace target",
    ),
    (
        "DNS 変更後の接続障害",
        "DNS",
        "誤った宛先へのレコード変更",
        "lookup error: no such host",
        "Restore previous record",
    ),
    (
        "コンテナ再起動",
        "Container",
        "メモリ制限超過",
        "OOMKilled exit 137 restarting",
        "Apply memory limit adjustment",
    ),
    (
        "CPU 飽和による遅延",
        "Worker",
        "計算量増加による CPU 飽和",
        "CPU utilization 98%: deadline exceeded",
        "Limit parallel work",
    ),
    (
        "アクセス急増",
        "Gateway",
        "キャンペーン流入で処理能力超過",
        "request queue full: traffic spike",
        "Add serving capacity",
    ),
    (
        "オートスケーリングの遅延",
        "Scaling",
        "長いクールダウン",
        "scaling delayed: insufficient capacity",
        "Set desired count",
    ),
    (
        "バッチ競合",
        "Batch",
        "同時実行でロック競合",
        "lock wait timeout",
        "Pause overlapping job",
    ),
    (
        "API 互換性の破壊",
        "API",
        "必須フィールドの変更",
        "schema mismatch: unknown field",
        "Revert schema",
    ),
    (
        "キャッシュ失効と DB 負荷",
        "Cache",
        "同一 TTL で一斉に失効",
        "cache misses: database overloaded",
        "Warm hot keys",
    ),
    (
        "外部 API 遅延",
        "Partner",
        "外部サービスの遅延",
        "upstream timeout",
        "Enable fallback",
    ),
    (
        "キュー滞留",
        "Queue",
        "ワーカーの処理能力不足",
        "oldest message age exceeds 120s",
        "Scale consumers",
    ),
    (
        "ロールバックでの復旧",
        "ECS",
        "不正な環境変数",
        "configuration error: invalid environment",
        "Rollback release",
    ),
    (
        "リージョン部分障害",
        "Regional",
        "東京のみの経路異常",
        "unreachable origin ap-northeast-1",
        "Shift traffic",
    ),
    (
        "複合障害",
        "Database",
        "DB ロックと独立したキャッシュ停止",
        "lock wait timeout",
        "Resolve lock and restart cache",
    ),
    (
        "障害と無関係なデプロイ",
        "Redis",
        "Redis 側で接続上限到達。別サービスのデプロイは無関係",
        "connection limit exceeded",
        "Expand Redis capacity",
    ),
];

pub fn create(path: &Path, scenario: &str, rows: Option<u64>) -> io::Result<()> {
    if let Some(n) = rows {
        fs::create_dir(path)?;
        let mut f = BufWriter::new(File::create_new(path.join("benchmark.log"))?);
        for i in 0..n {
            writeln!(
                f,
                "{} service=API status={} latency_ms={} request_id=req-{i}",
                1797091200000u64 + i,
                if i % 100 == 0 { 503 } else { 200 },
                i % 400
            )?
        }
        return f.flush();
    }
    if scenario == "all" {
        fs::create_dir(path)?;
        for i in 1..=20 {
            one(&path.join(format!("{i:02}")), i)?
        }
        return Ok(());
    }
    let i = scenario
        .parse::<usize>()
        .ok()
        .filter(|i| (1..=20).contains(i))
        .ok_or(io::ErrorKind::InvalidInput)?;
    one(path, i)
}
fn one(path: &Path, i: usize) -> io::Result<()> {
    let (title, svc, cause, error, action) = CASES[i - 1];
    fs::create_dir(path)?;
    let logs = path.join("logs");
    fs::create_dir(&logs)?;
    let base = "2026-12-12T16:55:00Z".parse::<DateTime<Utc>>().unwrap();
    let time = |second: i64| base + Duration::seconds(second);
    let mut alb = BufWriter::new(File::create_new(logs.join("alb.log"))?);
    let (mut requests, mut failed) = (0, 0);
    let mut expected = vec![];
    let mut row = 0;
    let mut sample_trace = String::new();
    for k in 0..=180 {
        let bad = (60..126).contains(&k);
        let count = if i == 10 && bad {
            9
        } else {
            1 + (k * 7 % 5) / 2
        };
        for j in 0..count {
            let fail = bad
                && match i {
                    1 => (k + j) % 3 != 1,
                    6 | 18 => j == 0 && k % 4 != 0,
                    9 | 15 => (k + j) % 6 == 0,
                    11 => k < 95 && j == 0,
                    19 => (k + j) % 4 != 3,
                    _ => (k + j + i as i64) % (2 + i as i64 % 4) == 0,
                };
            requests += 1;
            failed += i32::from(fail);
            let status = if fail {
                if k % 4 == 0 { 504 } else { 502 }
            } else {
                200
            };
            let t = time(k * 5) + Duration::milliseconds(300 * j);
            let latency = if bad {
                let base = match i {
                    2 | 4 | 15 => 2.91,
                    9 | 10 | 14 => 1.2,
                    _ => 0.28,
                };
                base + ((k * 11 + j) % 17) as f64 * 0.048
            } else {
                0.018 + ((k * 11 + j) % 10) as f64 * 0.004
            };
            let target = if fail { 42 } else { 44 };
            let endpoint = if k % 5 == 0 {
                "/v1/orders"
            } else {
                "/checkout"
            };
            writeln!(
                alb,
                r#"https {} app/store/abcdef1234567890 192.0.2.9:51324 10.0.0.{target}:8080 0.001 {latency:.3} 0.001 {status} {status} 183 504 "GET https://store.example.test:443{endpoint}?session=demo HTTP/1.1" "Sample/1" ECDHE-RSA-AES128-GCM-SHA256 TLSv1.2 arn:aws:elasticloadbalancing:ap-northeast-1:123456789012:targetgroup/demo/abc "Root=1-67500000-{row:024x}" "store.example.test" "-" 1 {} "forward" "-" "-" "10.0.0.{target}:8080" "{status}" "-" "-" TID_demo"#,
                t.format("%Y-%m-%dT%H:%M:%S%.6fZ"),
                t.format("%Y-%m-%dT%H:%M:%S%.6fZ")
            )?;
            if i == 1 && k == 60 && j == 0 {
                sample_trace = format!("1-67500000-{row:024x}");
            }
            row += 1;
            expected.push(json!([t, "ALB", status]))
        }
    }
    alb.flush()?;
    let save = |name: &str, value: serde_json::Value| fs::write(logs.join(name), value.to_string());
    let mut cw = vec![];
    for k in [
        15,
        298,
        if i == 1 { 299 } else { 314 },
        348,
        390,
        421,
        460,
        525,
        572,
        628,
        645,
        731,
    ] {
        let bad = (298..630).contains(&k);
        let msg = if bad { error } else { "probe OK" };
        let stream = if i == 1 { "Checkout" } else { svc };
        let mut app = json!({"service":stream,"message":msg,"severity":if bad{"error"}else{"info"},"request_id":format!("req-{k}"),"resource":"checkout-v2"});
        // Keep the displayed stream name, but match the application tag used by the ALB bindings.
        if i == 1 {
            app["application_service"] = json!("checkout");
        }
        if i == 1 && k == 299 {
            app["trace_id"] = json!(sample_trace);
        }
        cw.push(json!({"logStreamName":"store/checkout/demo","timestamp":time(k).timestamp_millis(),"ingestionTime":time(k+1).timestamp_millis(),"message":app.to_string(),"eventId":k.to_string()}));
        expected.push(json!([time(k), stream, msg]))
    }
    save("cloudwatch.json", json!({"events":cw}))?;
    let mut events = vec![];
    let mut marker = |k: i64, service: &str, kind: &str, message: &str| {
        let mut event =
            json!({"timestamp":time(k),"service":service,"kind":kind,"message":message});
        if i == 1 && matches!(kind, "deploy_start" | "deploy_end" | "rollback") {
            event["application_service"] = json!("checkout");
            event["version"] = json!(if kind == "rollback" { "v1" } else { "v2" });
        }
        events.push(event.to_string());
        expected.push(json!([time(k), service, message]))
    };
    if matches!(i, 1 | 13 | 17 | 20) {
        let label = if i == 20 { "Docs CI" } else { "GitHub Actions" };
        marker(180, label, "deploy_start", "Deployment started · build 281");
        marker(275, label, "deploy_end", "Deployment completed · build 281");
    }
    if i == 19 {
        marker(
            331,
            "Cache",
            "connection_error",
            "Independent cache connection failure",
        )
    }
    if i == 18 {
        marker(352, "Regional", "other", "us-west-2 probe OK")
    }
    marker(331, "Monitor", "alert", "HTTP 5xx above threshold");
    marker(
        535,
        "Operations",
        if matches!(i, 1 | 13 | 17) {
            "rollback"
        } else {
            "config_change"
        },
        action,
    );
    marker(
        661,
        "Monitor",
        "alert_resolved",
        "Error rate back to normal",
    );
    fs::write(logs.join("events.jsonl"), events.join("\n") + "\n")?;
    if matches!(i, 1 | 17) {
        let mut ecs = vec![];
        for (k, msg) in [
            (223, "(service checkout) has started 1 tasks"),
            (
                335,
                "(service checkout) (task t2) is unhealthy in target-group web",
            ),
            (590, "(service checkout) has started 1 tasks"),
            (645, "(service checkout) deployment completed."),
        ] {
            ecs.push(json!({"id":format!("e-{k}"),"createdAt":time(k),"message":msg}));
            expected.push(json!([time(k), "ECS", msg]));
        }
        save(
            "ecs.json",
            json!({"services":[{"serviceName":"checkout","events":ecs}]}),
        )?;
    }
    let op = match i {
        7 => "ChangeResourceRecordSets",
        4 | 5 => "UpdateFunctionConfiguration",
        _ => "UpdateService",
    };
    let origin = match i {
        7 => "route53",
        4 | 5 => "lambda",
        _ => "ecs",
    };
    let op_time = if i == 7 { 201 } else { 536 };
    save(
        "cloudtrail.json",
        json!({"Records":[{"eventVersion":"1.09","eventTime":time(op_time),"eventSource":format!("{origin}.amazonaws.com"),"eventName":op,"awsRegion":"ap-northeast-1","recipientAccountId":"123456789012","requestParameters":{"service":"checkout-v2"},"eventID":"demo-operation"}]}),
    )?;
    expected.push(json!([time(op_time), "CloudTrail", op]));
    let mut manual = String::from("timestamp,service,kind,message\n");
    for (k, kind, msg) in [
        (365, "recognition", "当番が障害を認知"),
        (380, "investigation_start", "影響範囲の調査を開始"),
        (416, "response_start", "復旧作業を開始"),
        (722, "recovery_confirmed", "注文の疎通確認が成功"),
    ] {
        manual.push_str(&format!(
            "{},Manual,{kind},{msg}\n",
            time(k).with_timezone(&chrono_tz::Asia::Tokyo).to_rfc3339()
        ));
        expected.push(json!([time(k), "Manual", msg]));
    }
    fs::write(logs.join("manual.csv"), manual)?;
    expected.sort_by_key(|x| x[0].as_str().unwrap().parse::<DateTime<Utc>>().unwrap());
    fs::write(path.join("expected.json"),json!({"scenario":i,"title":title,"system":format!("ALB → checkout → {svc}"),"cause":cause,"expected_anomaly":"5xx and latency increase, 17:00–17:05:30 UTC","avoid":if i==20{"Do not blame the coincident deployment"}else{"Do not identify a cause solely by proximity"},"requests":requests,"failed":failed,"success":requests-failed,"error_rate":100.*failed as f64/requests as f64,"timeline":expected}).to_string())?;
    let mut mappings = String::new();
    if i == 1 {
        for suffix in ["ecs.json", "cloudwatch.json", "events.jsonl", "alb.log"] {
            mappings.push_str(&format!("\n[[files]]\nsuffix = \"{suffix}\"\nenv = \"production\"\naccount = \"123456789012\"\nregion = \"ap-northeast-1\"\n"));
        }
        for (ip, task, version) in [("10.0.0.42", "t2", "v2"), ("10.0.0.44", "t1", "v1")] {
            mappings.push_str(&format!(
                r#"
[[resources]]
ip = "{ip}"
port = 8080
id = "{task}"
type = "ecs_task"
name = "checkout"
version = "{version}"
account = "123456789012"
region = "ap-northeast-1"
valid_from = "2026-12-12T16:54:00Z"
valid_to = "2026-12-12T17:11:00Z"
"#
            ));
        }
    }
    fs::write(
        path.join("report.toml"),
        format!(
            "title = \"{title}\"\nsummary = \"架空の障害演習 {i:02}  ·  注文 API のエラーと復旧状況\"\ntimezone = \"Asia/Tokyo\"\n[analysis]\nperiod_requests = 250000\nmin_requests = 2\n{mappings}"
        ),
    )
}
