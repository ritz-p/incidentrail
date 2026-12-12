use crate::Event;

/// Keep explicit labels, then try service-specific rules before ordinary message rules.
pub fn classify(e: &mut Event) {
    let text = e.message.to_lowercase();
    let level = e.severity.trim().to_ascii_lowercase();
    if e.kind.trim().is_empty() {
        e.kind = service_rule(e, &text)
            .unwrap_or_else(|| common_rule(e, &text, &level))
            .into();
    }
    e.severity = match level.as_str() {
        "fatal" | "panic" | "critical" | "crit" | "emerg" => "critical",
        "err" | "error" | "severe" => "error",
        "warning" | "warn" => "warn",
        "debug" | "trace" => "debug",
        "" if e.status.is_some_and(|s| s >= 500) || failure_kind(&e.kind) => "error",
        "" if e.kind == "http_error" || e.kind == "alert" || e.kind == "rollback" => "warn",
        _ => "info",
    }
    .into();
}

fn service_rule(e: &Event, text: &str) -> Option<&'static str> {
    let has = |s: &str| text.contains(s);
    match e.format.as_str() {
        "cloudtrail" => {
            if !e.error_code.is_empty() {
                return Some("app_error");
            }
            let action = text.split(|c: char| !c.is_ascii_alphanumeric()).find(|x| {
                [
                    "update", "put", "set", "modify", "delete", "create", "change", "rollback",
                    "revert", "register", "start", "stop",
                ]
                .iter()
                .any(|p| x.starts_with(p))
            })?;
            if action.starts_with("rollback") || action.starts_with("revert") {
                Some("rollback")
            } else if action == "createdeployment" || action == "startdeployment" {
                Some("deploy_start")
            } else if action.starts_with("start") {
                Some("resource_start")
            } else if action.starts_with("stop") {
                Some("resource_stop")
            } else {
                Some("config_change")
            }
        }
        "ecs" if has("unhealthy") || has("failed health") => Some("health_failed"),
        "ecs" if has("deployment") && has("failed") => Some("deploy_failed"),
        "ecs" if has("deployment") && (has("completed") || has("complete.")) => Some("deploy_end"),
        "ecs" if has("started") && has("task") => Some("resource_start"),
        "ecs" if (has("stopped") || has("draining")) && has("task") => Some("resource_stop"),
        _ => None,
    }
}

fn common_rule(e: &Event, t: &str, level: &str) -> &'static str {
    let any = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if let Some(status @ 100..=599) = e.status {
        return if status >= 400 {
            "http_error"
        } else {
            "request"
        };
    }
    if e.manual {
        if any(&["復旧確認", "recovery confirmed", "verified recovery"]) {
            return "recovery_confirmed";
        }
        if any(&[
            "障害認知",
            "障害を認知",
            "acknowledged",
            "incident recognized",
        ]) {
            return "recognition";
        }
        if any(&["調査開始", "investigation started"]) {
            return "investigation_start";
        }
        if any(&["対応開始", "response started", "mitigation started"]) {
            return "response_start";
        }
    }
    let failed = any(&["failed", "failure", "unhealthy", "失敗", "異常"]);
    let started = any(&["started", "starting", " start", "開始", "起動"]);
    let done = any(&[
        "resolved",
        "complete",
        "finished",
        "succeeded",
        "healthy",
        "recovered",
        "復旧",
        "回復",
        "解消",
        "完了",
    ]);
    if any(&["rollback", "rolled back", "rolling back", "ロールバック"]) {
        return "rollback";
    }
    if any(&[
        "health check",
        "healthcheck",
        "health-check",
        "ヘルスチェック",
    ]) {
        if failed {
            return "health_failed";
        }
        if done || any(&["passed"]) {
            return "health_recovered";
        }
    }
    if any(&["deploy", "デプロイ"]) {
        if failed {
            return "deploy_failed";
        }
        if done {
            return "deploy_end";
        }
        if started || any(&["deploying"]) {
            return "deploy_start";
        }
    }
    if any(&["alert", "アラート", "alarm state"]) {
        return if done { "alert_resolved" } else { "alert" };
    }
    if any(&["timeout", "timed out", "タイムアウト"]) {
        return "timeout";
    }
    if any(&[
        "connection refused",
        "connection error",
        "connection reset",
        "failed to connect",
        "could not connect",
        "接続エラー",
        "接続失敗",
    ]) {
        return "connection_error";
    }
    if any(&["scaling", "scale out", "scale in", "スケーリング"]) {
        return "scaling";
    }
    if any(&["configuration changed", "config changed", "設定変更"]) {
        return "config_change";
    }
    if any(&[
        "container",
        "instance",
        "task",
        "resource",
        "タスク",
        "コンテナ",
    ]) {
        if any(&["stopped", "terminated", "停止"]) {
            return "resource_stop";
        }
        if started || any(&["restart"]) {
            return "resource_start";
        }
    }
    if e.manual {
        return "manual";
    }
    if !e.error_code.is_empty()
        || matches!(level, "error" | "err" | "fatal" | "critical" | "panic")
        || any(&["exception", "エラー", "out of memory", "oomkilled"])
        || t.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|x| matches!(x, "error" | "fatal" | "panic" | "failed"))
    {
        return "app_error";
    }
    "other"
}

fn failure_kind(kind: &str) -> bool {
    matches!(
        kind,
        "app_error" | "timeout" | "connection_error" | "deploy_failed" | "health_failed"
    )
}

pub fn is_error(e: &Event) -> bool {
    matches!(e.severity.as_str(), "critical" | "error")
        || failure_kind(&e.kind)
        || matches!(e.status, Some(400..=599))
        || e.kind == "http_error"
}

pub fn is_change(e: &Event) -> bool {
    matches!(
        e.kind.as_str(),
        "deploy_start"
            | "deploy_end"
            | "deploy_failed"
            | "rollback"
            | "config_change"
            | "scaling"
            | "resource_start"
            | "resource_stop"
    )
}
