use crate::{Event, engine::Report};
use chrono_tz::Tz;
use serde_json::Value;
use std::fmt::Write;
mod english;
mod postmortem;

pub fn render(r: &Report, format: &str) -> Result<String, String> {
    localized(r, format, "ja")
}
pub fn localized(r: &Report, format: &str, language: &str) -> Result<String, String> {
    if !matches!(language, "ja" | "en") {
        return Err("expected ja or en".into());
    }
    Ok(match format {
        "json" => serde_json::to_string(r).map_err(|_| "JSON encoding failed")?,
        "html" => {
            let data = serde_json::to_string(r)
                .map_err(|_| "JSON encoding failed")?
                .replace('&', "\\u0026")
                .replace('<', "\\u003c")
                .replace('>', "\\u003e");
            include_str!("dashboard.html")
                .replace("/*__PAPER__*/", include_str!("paper.js"))
                .replace("/*__PRINT_STYLE__*/", include_str!("paper.css"))
                .replace("__INITIAL_LANGUAGE__", language)
                .replace("/*__TRACES__*/", include_str!("traces.js"))
                .replace("/*__VERSIONS__*/", include_str!("versions.js"))
                .replace("/*__TELEMETRY__*/", include_str!("telemetry.js"))
                .replace("/*__INVESTIGATION__*/", include_str!("investigation.js"))
                .replace("/*__CHANGES__*/", include_str!("changes.js"))
                .replace("/*__SCOPES__*/", include_str!("scopes.js"))
                .replace("/*__TOPOLOGY__*/", include_str!("topology.js"))
                .replace("/*__WORKSPACE__*/", include_str!("workspace.js"))
                .replace("/*__DIAGNOSIS__*/", include_str!("diagnosis.js"))
                .replace("/*__FLOWS__*/", include_str!("flows.js"))
                .replace("/*__BOARDS__*/", include_str!("boards.js"))
                .replacen("__REPORT_JSON__", &data, 1)
        }
        "csv" => csv_events(r).map_err(|_| "CSV encoding failed")?,
        "svg" => svg(r),
        "markdown" | "md" | "postmortem" if language == "en" => {
            english::render(r, format == "postmortem")
        }
        "markdown" | "md" => markdown(r),
        "postmortem" => postmortem::postmortem(r),
        "timeline" => timeline(r),
        _ => return Err("unknown format".into()),
    })
}
fn display(e: &Event, tz: Tz) -> String {
    e.utc
        .map(|t| t.with_timezone(&tz).to_rfc3339())
        .unwrap_or_else(|| "?".into())
}
fn safe(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
fn xml(s: &str) -> String {
    safe(s)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn md(s: &str) -> String {
    let mut out = String::new();
    for c in xml(s).chars() {
        if "\\\x60*_{}[]()|#!~".contains(c) {
            out.push('\\')
        }
        out.push(c)
    }
    out
}
fn timeline(r: &Report) -> String {
    let tz = r.timezone.parse().unwrap_or(chrono_tz::UTC);
    let mut out = String::new();
    for e in &r.events {
        writeln!(
            out,
            "{}\t{}\t{}\t{}\t{}\t{}:{}",
            display(e, tz),
            safe(&e.service),
            safe(&e.severity),
            safe(&e.kind),
            safe(&e.message),
            safe(&e.source),
            e.line
        )
        .unwrap();
    }
    out
}
fn csv_events(r: &Report) -> Result<String, csv::Error> {
    let mut w = csv::Writer::from_writer(Vec::new());
    w.write_record([
        "id",
        "utc",
        "original",
        "timezone",
        "offset_ms",
        "service",
        "resource",
        "kind",
        "severity",
        "status",
        "latency_ms",
        "message",
        "request_id",
        "trace_id",
        "source",
        "line",
    ])?;
    for e in &r.events {
        let row = [
            e.id.to_string(),
            display(e, chrono_tz::UTC),
            e.original.clone(),
            e.timezone.clone(),
            e.offset_ms.to_string(),
            e.service.clone(),
            e.resource.clone(),
            e.kind.clone(),
            e.severity.clone(),
            e.status.map(|s| s.to_string()).unwrap_or_default(),
            e.latency_ms.map(|s| s.to_string()).unwrap_or_default(),
            e.message.clone(),
            e.request_id.clone(),
            e.trace_id.clone(),
            e.source.clone(),
            e.line.to_string(),
        ];
        w.write_record(row.into_iter().map(|s| {
            if s.trim_start()
                .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
                || s.starts_with(['\t', '\n', '\r'])
            {
                format!("'{s}")
            } else {
                s
            }
        }))?;
    }
    Ok(String::from_utf8(w.into_inner().map_err(|e| e.into_error())?).expect("UTF-8 CSV"))
}
fn show(x: &Value) -> String {
    match x {
        Value::Null => "不明".into(),
        Value::String(s) => md(s),
        Value::Object(map) if map.is_empty() => "該当なし".into(),
        Value::Object(map) => map
            .iter()
            .map(|(name, n)| format!("{} {} 件", md(name), show(n)))
            .collect::<Vec<_>>()
            .join("、"),
        Value::Array(rows) if rows.is_empty() => "該当なし".into(),
        Value::Array(rows) => rows
            .iter()
            .map(|row| format!("{} {} 件", show(&row[0]), show(&row[1])))
            .collect::<Vec<_>>()
            .join("、"),
        Value::Number(v) if v.is_f64() => format!("{:.3}", v.as_f64().unwrap()),
        _ => md(&x.to_string()),
    }
}
fn slo_summary(v: &Value) -> String {
    let mut text = String::new();
    let basis = if v["assumed"] == true {
        "対象期間の母数は設定値を使用した試算"
    } else {
        "観測範囲で計算"
    };
    writeln!(text, "{}（{}）\n", show(&v["type"]), basis).unwrap();
    for (label, key) in [
        ("目標 (%)", "target_pct"),
        ("観測 SLI (%)", "sli_pct"),
        ("予算", "budget"),
        ("消費量", "bad"),
        ("消費率 (%)", "consumed_pct"),
        ("残量", "remaining"),
        ("バーンレート", "burn_rate"),
        (
            "同規模の障害がもう一度発生した場合の消費率 (%)",
            "repeat_consumed_pct",
        ),
    ] {
        writeln!(text, "- {label} {}", show(&v[key])).unwrap()
    }
    text
}
fn markdown(r: &Report) -> String {
    let tz = r.timezone.parse().unwrap_or(chrono_tz::UTC);
    let s = &r.stats;
    let mut out = format!(
        "# {}\n\n## 障害概要\n\n{}\n\n",
        md(&r.title),
        if r.summary.is_empty() {
            "（要記入）".into()
        } else {
            md(&r.summary)
        }
    );
    if r.truncated {
        out.push_str("> 一部の記録のみを集計。全件の統計ではありません。\n\n")
    }
    for (name, key) in [
        ("発生推定", "start"),
        ("検知", "detected"),
        ("認知", "recognized"),
        ("対応開始", "response_started"),
        ("復旧推定", "end"),
        ("復旧確認", "recovery_confirmed"),
        ("推定継続時間 (ms)", "duration_ms"),
    ] {
        let evidence = if key == "duration_ms" {
            format!(
                "{} → {}",
                show(&s["evidence"]["start"]),
                show(&s["evidence"]["end"])
            )
        } else {
            show(&s["evidence"][key])
        };
        let value = s[key]
            .as_str()
            .and_then(|t| t.parse::<chrono::DateTime<chrono::Utc>>().ok())
            .map(|t| t.with_timezone(&tz).to_rfc3339())
            .unwrap_or_else(|| show(&s[key]));
        writeln!(out, "- {name} {value} 〔根拠 ID {evidence}〕").unwrap()
    }
    writeln!(out,"\n## 影響範囲と影響件数\n\nHTTP 失敗 {} / {} 件。サービス別エラー件数は {}。顧客影響は要確認。\n\n## 時系列 ({})\n\n|時刻|サービス|分類|記録|出典|\n|---|---|---|---|---|",s["failed"],s["requests"],show(&s["errors_by_service"]),r.timezone).unwrap();
    for e in &r.events {
        writeln!(
            out,
            "|{}|{}{}|{}|{}|#{} {}:{}|",
            display(e, tz),
            if e.manual { "[手動] " } else { "" },
            md(&e.service),
            md(&e.kind),
            md(&e.message),
            e.id,
            md(&e.source),
            e.line
        )
        .unwrap()
    }
    writeln!(
        out,
        "\n## 発生した事象\n\nエラー分類と件数 {}\n",
        show(&s["error_ranking"])
    )
    .unwrap();
    for (heading, group) in [
        ("障害直前の変更", 0),
        ("実施した対応", 1),
        ("復旧確認方法", 2),
    ] {
        writeln!(out, "## {heading}\n").unwrap();
        let mut count = 0;
        let start = s["start"]
            .as_str()
            .and_then(|x| x.parse::<chrono::DateTime<chrono::Utc>>().ok());
        for e in &r.events {
            let include = match group {
                0 => {
                    (e.kind.starts_with("deploy_") || e.kind == "config_change")
                        && e.utc
                            .zip(start)
                            .is_some_and(|(t, u)| t <= u && u - t <= chrono::Duration::minutes(30))
                }
                1 => {
                    matches!(
                        e.kind.as_str(),
                        "response_start" | "rollback" | "investigation_start"
                    ) || e.manual && e.kind == "manual"
                }
                _ => e.kind == "recovery_confirmed",
            };
            if include {
                count += 1;
                writeln!(out, "- #{} {}", e.id, md(&e.message)).unwrap()
            }
        }
        if count == 0 {
            out.push_str("（要記入）\n")
        }
        out.push('\n');
    }
    writeln!(out,"## 原因候補\n\n（要調査。時刻の近さだけでは因果関係は判断できません）\n\n## 確認された原因\n\n（要記入）\n\n## SLO への影響\n\n{}\n\n## 再発防止策\n\n- [ ] 要記入\n\n## 今後の対応事項\n\n- [ ] 担当者・期限を記入\n\n## 参考資料\n\n入力 {} ファイル、解析失敗 {} 件、時刻未解決 {} 件。出典は入力識別子と行またはレコード番号。\n",slo_summary(&s["slo"]),r.files.len(),r.failed,r.unknown).unwrap();
    for f in &r.files {
        writeln!(
            out,
            "- {} ({}) {} 件",
            md(&f.source),
            md(&f.format),
            f.records
        )
        .unwrap()
    }
    out
}
fn svg(r: &Report) -> String {
    let mut lanes = std::collections::BTreeMap::new();
    for e in &r.events {
        let n = lanes.len();
        lanes.entry(&e.service).or_insert(72 + 36 * n);
    }
    let h = 110 + 36 * lanes.len();
    let mut out = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1080 {h}" font-family="sans-serif" font-size="13" fill="#e4efff"><rect width="100%" height="100%" fill="#0f1929"/><text x="24" y="30" font-size="17">incidentrail / {}</text>"##,
        xml(&r.title)
    );
    for (label, y) in &lanes {
        write!(
            out,
            r##"<text x="24" y="{}">{}</text><path d="M200 {y}H1040" stroke="#33455f"/>"##,
            y + 5,
            xml(label)
        )
        .unwrap()
    }
    let mut times = r.events.iter().filter_map(|e| e.utc);
    if let Some(a) = times.next() {
        let b = times.next_back().unwrap_or(a);
        for e in &r.events {
            if let Some(t) = e.utc {
                let x = 200.
                    + 840. * (t - a).num_milliseconds() as f64
                        / (b - a).num_milliseconds().max(1) as f64;
                let color = if matches!(e.severity.as_str(), "error" | "critical") {
                    "#ff776e"
                } else if e.manual {
                    "#cc99ff"
                } else {
                    "#48d5c1"
                };
                write!(out,r#"<circle cx="{x:.1}" cy="{}" r="5" fill="{color}"><title>#{}, {} {}</title></circle>"#,lanes[&e.service],e.id,t,xml(&e.message)).unwrap()
            }
        }
        write!(out, r#"<text x="200" y="{}">{a} — {b}</text>"#, h - 20).unwrap()
    }
    out.push_str("</svg>");
    out
}
