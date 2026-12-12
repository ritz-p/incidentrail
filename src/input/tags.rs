//! Promote an allowlist of attributes. Never copy arbitrary tags into facets.
use crate::Event;
use serde_json::Value;
use std::collections::BTreeMap;

fn canonical(name: &str) -> Option<&'static str> {
    Some(match name.to_ascii_lowercase().as_str() {
        "environment" | "env" | "dd.env" | "deployment.environment.name" => "env",
        "service" | "app" | "dd.service" | "service.name" | "service_name" => "service",
        "version" | "dd.version" | "service.version" | "app_version" => "version",
        "account" | "account_id" | "aws_account" | "aws_account_id" => "account",
        "region" | "awsregion" | "aws_region" => "region",
        "az" | "availability_zone" | "availabilityzone" => "az",
        "cloud" | "cloud.provider" => "cloud",
        "span_id" | "spanid" | "dd.span_id" => "span_id",
        "cluster" | "clustername" | "cluster_name" => "cluster",
        "host" | "hostname" => "host",
        _ => return None,
    })
}
pub fn insert(tags: &mut BTreeMap<String, String>, name: &str, s: &str) {
    if let Some(key) = canonical(name) {
        let s = s.trim();
        if !matches!(s, "" | "-") && s.len() <= 512 {
            tags.insert(key.into(), s.into());
        }
    }
}
fn object(e: &mut Event, obj: &Value) {
    if let Some(map) = obj.as_object() {
        for (key, v) in map {
            match v {
                Value::String(s) => insert(&mut e.tags, key, s),
                Value::Number(n) => insert(&mut e.tags, key, &n.to_string()),
                _ => (),
            }
        }
    }
}
pub fn extract(e: &mut Event, v: &Value) {
    for list in [&v["tags"], &v["ddtags"]] {
        object(e, list);
        let strings = list
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .chain(list.as_str().into_iter().flat_map(|s| s.split(',')));
        for item in strings {
            if let Some((key, value)) = item.split_once(':') {
                insert(&mut e.tags, key.trim(), value)
            }
        }
    }
    object(e, &v["attributes"]);
    object(e, v);
    for key in ["env", "service", "version"] {
        if let Some(value) = v[key].as_str() {
            insert(&mut e.tags, key, value)
        }
    }
    if let Some(value) = v["application_service"].as_str() {
        insert(&mut e.tags, "service", value)
    }
}

pub fn normalize(e: &mut Event) {
    for (key, value) in [("region", &mut e.region), ("account", &mut e.account)] {
        if value.is_empty() {
            if let Some(s) = e.tags.get(key) {
                value.clone_from(s)
            }
        } else {
            e.tags.insert(key.into(), value.clone());
        }
    }
    if matches!(
        e.format.as_str(),
        "alb"
            | "nlb"
            | "ecs"
            | "cloudtrail"
            | "cloudwatch"
            | "cloudfront"
            | "apigateway"
            | "lambda"
            | "rds"
            | "elasticache"
    ) {
        e.tags.entry("cloud".into()).or_insert_with(|| "aws".into());
    }
}
