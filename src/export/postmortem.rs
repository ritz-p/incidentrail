//! Editable investigation notes, using only the retained report.
use super::{display, md, show};
use crate::{Event, analysis::is_error, engine::Report};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

fn label(text: &str) -> String {
    if text.is_empty() {
        "不明".into()
    } else {
        md(text)
    }
}

fn service(e: &Event) -> &str {
    e.tags
        .get("service")
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&e.service)
}

fn account(e: &Event) -> &str {
    if e.account.is_empty() {
        e.tags.get("account").map_or("", String::as_str)
    } else {
        &e.account
    }
}

fn env(e: &Event) -> &str {
    e.tags.get("env").map_or("", String::as_str)
}

fn same_target(e: &Event, c: &Value) -> bool {
    service(e) == c["service"]
        && env(e) == c["env"]
        && account(e) == c["account"]
        && e.region == c["region"]
        && e.format == c["format"]
        && if c["resource_key"] == "" {
            e.resources.iter().all(|r| r.key.is_empty())
        } else {
            e.resources.iter().any(|r| r.key == c["resource_key"])
        }
}

fn reason(code: &Value) -> &'static str {
    match code.as_str() {
        Some("early_error") => "同じ環境内で最初の異常",
        Some("high_error_rate") => "HTTP 失敗率がしきい値以上",
        Some("repeated_errors") => "複数回の異常",
        Some("linked_errors") => "関連サービスの異常",
        Some("preceding_change") => "同じサービスの先行変更",
        _ => "追加調査が必要",
    }
}

pub(super) fn postmortem(r: &Report) -> String {
    let stats = &r.stats;
    let mut out = String::from("# 障害振り返り（草案）\n\n");
    if !r.title.is_empty() {
        writeln!(out, "**{}**\n", md(&r.title)).unwrap();
    }
    writeln!(out, "記入者：＿＿　レビュー担当：＿＿　更新日：＿＿\n").unwrap();
    if !r.masked {
        out.push_str("> 注意：この出力は未マスキングです。共有範囲を確認してください。\n\n");
    }
    if r.truncated {
        out.push_str("> 保持上限に達しました。集計と根拠は保持分に限られます。\n\n");
    }
    out.push_str("## 概要と影響範囲\n\n");
    if !r.summary.is_empty() {
        writeln!(out, "{}\n", md(&r.summary)).unwrap();
    }
    let rate = stats["error_rate"]
        .as_f64()
        .map_or_else(|| "不明".into(), |x| format!("{x:.2}%"));
    writeln!(out,"保持イベント {} 件中、エラー {} 件。HTTP 記録 {} 件中、失敗 {} 件（{}）。複数の観測箇所で同じ要求を数える場合があります。\n",
        r.events.len(),show(&stats["errors"]),show(&stats["requests"]),show(&stats["failed"]),rate).unwrap();
    out.push_str("利用者への影響・件数・対象機能：＿＿\n\n");
    let mut impacted = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for e in r.events.iter().filter(|e| is_error(e)) {
        let row = impacted
            .entry((env(e), account(e), &e.region, service(e)))
            .or_insert((0, e.id));
        row.0 += 1;
    }
    if impacted.is_empty() {
        out.push_str("保持した記録からはエラーを確認できませんでした。\n\n");
    } else {
        let mut groups: Vec<_> = impacted.into_iter().collect();
        groups.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
        writeln!(
            out,
            "異常を観測したサービス（全 {} 組、件数順に最大 10 組）\n",
            groups.len()
        )
        .unwrap();
        out.push_str("| 環境 | アカウント | リージョン | サービス | エラー件数 | 初出 |\n|---|---|---|---|---:|---|\n");
        for ((env, account, region, service), (count, id)) in groups.into_iter().take(10) {
            ids.insert(id);
            writeln!(
                out,
                "| {} | {} | {} | {} | {count} | #{id} |",
                label(env),
                label(account),
                label(region),
                label(service)
            )
            .unwrap();
        }
        out.push('\n');
    }
    out.push_str("## 主な時刻（推定）\n\nレポート全体の目安です。異なる環境や障害が混在していないか確認してください。\n\n");
    for (key, name) in [
        ("start", "発生"),
        ("detected", "検知"),
        ("recognized", "認知"),
        ("response_started", "対応開始"),
        ("end", "収束"),
        ("recovery_confirmed", "復旧確認"),
    ] {
        if let Some(id) = stats["evidence"][key].as_u64() {
            ids.insert(id);
            writeln!(out, "- {name}　{}（#{id}）", show(&stats[key])).unwrap();
        } else {
            writeln!(out, "- {name}　不明").unwrap();
        }
    }
    out.push_str("\n## 原因候補と反証の確認\n\n点数は調査の優先順位です。時刻の近さや同じリソースの記録だけでは原因を確定できません。\n\n");
    let candidates = stats["investigation"]["ranking"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    if candidates.is_empty() {
        out.push_str("根拠不足のため順位を付けられません。サービス名や対象リソース、エラー時の記録を確認してください。\n\n");
    }
    for (index, c) in candidates.iter().take(5).enumerate() {
        let key = c["resource_key"].as_str().unwrap_or("");
        let target = if key.is_empty() {
            "リソース未特定".into()
        } else {
            format!("{}（{}）", show(&c["resource_id"]), md(key))
        };
        writeln!(
            out,
            "### {}. {} ／ {}（{} 点）\n",
            index + 1,
            show(&c["service"]),
            target,
            show(&c["score"])
        )
        .unwrap();
        writeln!(
            out,
            "- 環境 {} ／ アカウント {} ／ リージョン {} ／ 形式 {}",
            label(c["env"].as_str().unwrap_or("")),
            label(c["account"].as_str().unwrap_or("")),
            label(c["region"].as_str().unwrap_or("")),
            show(&c["format"])
        )
        .unwrap();
        let why: Vec<_> = c["reasons"]
            .as_array()
            .into_iter()
            .flatten()
            .map(reason)
            .collect();
        writeln!(
            out,
            "- エラー {} 件。HTTP 失敗 {} / {} 件。{}",
            show(&c["errors"]),
            show(&c["failed"]),
            show(&c["requests"]),
            if why.is_empty() {
                "加点条件なし".into()
            } else {
                why.join("、")
            }
        )
        .unwrap();
        out.push_str("- 根拠");
        for id in c["evidence"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
        {
            ids.insert(id);
            write!(out, " #{id}").unwrap();
        }
        out.push('\n');
        if let Some(e) = r
            .events
            .iter()
            .find(|e| matches!(e.status, Some(200..=299)) && !is_error(e) && same_target(e, c))
        {
            ids.insert(e.id);
            writeln!(out,"- 反証の手掛かり：同じ対象に HTTP 2xx の記録があります（#{}）。時刻や経路の違いを確認してください。",e.id).unwrap();
        } else {
            out.push_str("- 根拠不足：同じ対象の HTTP 2xx を確認できません。正常時の記録や別経路と照合してください。\n");
        }
        out.push_str("- 検証内容と結論：＿＿\n\n");
    }
    out.push_str("## 時系列と根拠イベント\n\n番号はこのレポート内のイベント ID です。引用は本文の先頭 160 文字までです。\n\n");
    if ids.is_empty() {
        out.push_str("引用可能な根拠イベントはありません。\n");
    } else {
        out.push_str("| ID | 時刻（UTC） | サービス | 種別 | HTTP | 本文抜粋 | 入力と行 |\n|---|---|---|---|---|---|---|\n");
        for e in r.events.iter().filter(|e| ids.contains(&e.id)) {
            let time = if e.utc.is_some() {
                display(e, chrono_tz::UTC)
            } else {
                "時刻不明".into()
            };
            let excerpt: String = e.message.chars().take(160).collect();
            let status = e.status.map_or_else(|| "—".into(), |s| s.to_string());
            writeln!(
                out,
                "| #{} | {} | {} | {} | {} | {} | {}:{} |",
                e.id,
                time,
                label(service(e)),
                label(&e.kind),
                status,
                md(&excerpt),
                md(&e.source),
                e.line
            )
            .unwrap();
        }
    }
    out.push_str("\n## 確認した原因と対応\n\n- 原因と検証結果：＿＿\n- 緩和策と復旧確認方法：＿＿\n- うまくいった点と改善点：＿＿\n\n## 再発防止策\n\n| 対策 | 担当 | 期限 | 完了条件 | 状態 |\n|---|---|---|---|---|\n| ＿＿ | ＿＿ | ＿＿ | ＿＿ | 未着手 |\n");
    out
}
