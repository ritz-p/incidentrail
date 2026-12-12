//! The account and Region receiving a notification may be different from
//! those affected. Only explicit, closed intervals can yield candidates.
use super::{Event, Result, Value, aws, json, required, stamp, text};
use chrono::{DateTime, Utc};
use std::collections::BTreeMap;

fn timestamp(v: &Value) -> String {
    let s = stamp(v);
    DateTime::parse_from_rfc2822(&s).map_or(s, |t| t.to_utc().to_rfc3339())
}

fn affected(e: &mut Event, id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 2048 {
        return Err("invalid affected entity");
    }
    let mut name = id;
    let mut kind = "health_entity";
    if id.starts_with("arn:") {
        let parts: Vec<_> = id.splitn(6, ':').collect();
        if parts.len() != 6
            || (!parts[3].is_empty() && parts[3] != e.region)
            || (!parts[4].is_empty() && parts[4] != e.account)
        {
            return Err("AWS Health entity scope mismatch");
        }
        let path = parts[5];
        match parts[2] {
            "ecs" if path.starts_with("task/") => kind = "ecs_task",
            "elasticloadbalancing" if path.starts_with("loadbalancer/app/") => {
                kind = "alb";
                name = &path["loadbalancer/".len()..]
            }
            "ec2" if path.starts_with("instance/") => {
                kind = "ec2_instance";
                name = &path["instance/".len()..]
            }
            "rds" if path.starts_with("db:") => {
                kind = "rds";
                name = &path["db:".len()..]
            }
            _ => {}
        }
    }
    if matches!(name, "" | "-" | "unknown" | "null") {
        return Err("invalid affected entity");
    }
    e.reference(kind, name, "affected", "observed");
    Ok(())
}

pub(super) fn event(v: &Value) -> Result<Event> {
    let bridge = v["source"] == "aws.health";
    let detail = if bridge { &v["detail"] } else { v };
    let arn = required(detail, if bridge { "eventArn" } else { "arn" })?;
    let service = required(detail, "service")?;
    let category = required(detail, "eventTypeCategory")?;
    let code = required(detail, "eventTypeCode")?;
    let scope = text(detail, "eventScopeCode");
    let mut e = aws("aws_health", service, "aws_health", arn);
    e.kind = "aws_health".into();
    e.original = timestamp(&detail["startTime"]);
    e.region = text(detail, if bridge { "eventRegion" } else { "region" }).into();
    if scope == "ACCOUNT_SPECIFIC" {
        e.account = text(detail, if bridge { "affectedAccount" } else { "account" }).into();
    }
    let status = text(detail, "statusCode");
    e.severity = if category == "issue" { "warn" } else { "info" }.into();
    e.message = format!("AWS Health · {code} · {status}");
    let end = timestamp(&detail["endTime"]);
    let end_ms = if end.is_empty() {
        None
    } else {
        let t = super::super::time::parse(&end, "UTC", 0, None)
            .map_err(|_| "invalid AWS Health end time")?
            .0;
        if super::super::time::parse(&e.original, "UTC", 0, None).is_ok_and(|(at, _, _)| at >= t) {
            return Err("invalid AWS Health interval");
        }
        Some(t.timestamp_millis())
    };
    if let Some(rows) = detail.get("affectedEntities") {
        let rows = rows
            .as_array()
            .filter(|r| r.len() <= 256)
            .ok_or("invalid or oversized AWS Health entity list")?;
        for row in rows {
            affected(&mut e, required(row, "entityValue")?)?;
        }
    }
    e.metadata = json!({"scope":scope,"category":category,"code":code,"status":status,
        "end_unix_ms":end_ms,"entity_count":e.resources.len(),"candidate_ids":[]});
    Ok(e)
}

fn service(e: &Event) -> Option<&'static str> {
    match e.format.as_str() {
        "performance_insights" | "rds" => Some("RDS"),
        "alb" | "nlb" => Some("ELASTICLOADBALANCING"),
        "vpc_flow" => Some("EC2"),
        "ecs" => Some("ECS"),
        "waf" => Some("WAF"),
        "cloudfront" => Some("CLOUDFRONT"),
        "apigateway" => Some("APIGATEWAY"),
        "elasticache" => Some("ELASTICACHE"),
        "lambda" => Some("LAMBDA"),
        _ => None,
    }
}

pub(crate) fn correlate_health(events: &mut [Event]) {
    if !events.iter().any(|e| e.format == "aws_health") {
        return;
    }
    // Events arrive in corrected, stable UTC order after masking and dedup.
    // Keep identifiers only. Search is bounded even for dense repeated notices.
    let mut index = BTreeMap::<_, Vec<_>>::new();
    for e in events.iter() {
        if let (Some(at), Some(svc)) = (e.utc, service(e)) {
            index
                .entry((e.account.as_str(), e.region.as_str(), svc))
                .or_default()
                .push((at, e));
        }
    }
    let mut matches = Vec::new();
    for (i, h) in events
        .iter()
        .enumerate()
        .filter(|(_, h)| h.format == "aws_health")
    {
        if h.metadata["scope"] != "ACCOUNT_SPECIFIC" || h.account.is_empty() || h.region.is_empty()
        {
            continue;
        }
        let (Some(start), Some(end_ms)) = (h.utc, h.metadata["end_unix_ms"].as_i64()) else {
            continue;
        };
        let Some(end) = DateTime::<Utc>::from_timestamp_millis(end_ms)
            .and_then(|t| t.checked_add_signed(chrono::TimeDelta::try_milliseconds(h.offset_ms)?))
        else {
            continue;
        };
        if end <= start {
            continue;
        }
        let svc = match h.service.as_str() {
            "ELB" => "ELASTICLOADBALANCING",
            s => s,
        };
        let Some(rows) = index.get(&(h.account.as_str(), h.region.as_str(), svc)) else {
            continue;
        };
        let window = &rows[rows.partition_point(|(at, _)| *at < start)
            ..rows.partition_point(|(at, _)| *at < end)];
        let entities = h
            .resources
            .iter()
            .filter(|r| r.role == "affected")
            .map(|r| r.id.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let mut ids = Vec::new();
        let mut partial = window.len() > 2048;
        for (_, e) in window.iter().take(2048) {
            if h.tags
                .get("env")
                .is_some_and(|env| e.tags.get("env") != Some(env))
            {
                continue;
            }
            if !entities.is_empty() && !e.resources.iter().any(|r| entities.contains(r.id.as_str()))
            {
                continue;
            }
            if ids.len() == 20 {
                partial = true;
                break;
            }
            ids.push(e.id);
        }
        let basis = if entities.is_empty() {
            "scope_time"
        } else {
            "scope_time_entity"
        };
        matches.push((i, ids, basis, partial));
    }
    for (i, ids, basis, partial) in matches {
        let metadata = &mut events[i].metadata;
        metadata["candidate_ids"] = json!(ids);
        metadata["match_basis"] = json!(basis);
        metadata["candidates_truncated"] = json!(partial);
    }
}
