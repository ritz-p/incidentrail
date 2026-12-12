//! Explicit local inventory. No lookup is attempted for unknown dates or overlapping matches.
use crate::Event;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

#[derive(Deserialize, Default, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Binding {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub ip: String,
    pub port: u16,
    pub name: String,
    pub version: String,
    pub environment: String,
    pub region: String,
    pub account: String,
    pub target_group: String,
    pub valid_from: Option<DateTime<Utc>>,
    pub valid_to: Option<DateTime<Utc>>,
}
#[derive(Default)]
pub(crate) struct Inventory(HashMap<SocketAddr, Vec<Binding>>);
impl Inventory {
    pub fn new(entries: Vec<Binding>) -> Result<Self, String> {
        let mut this = Self::default();
        for mut b in entries {
            if b.kind.is_empty() {
                b.kind = "ecs_task".into()
            }
            let ip = b.ip.parse::<IpAddr>().map_err(|_| "invalid resource IP")?;
            if b.port == 0
                || matches!(b.id.trim(), "" | "-" | "unknown" | "null")
                || !b
                    .kind
                    .bytes()
                    .all(|x| x.is_ascii_alphanumeric() || x == b'_')
                || b.valid_from.zip(b.valid_to).is_some_and(|(a, z)| a >= z)
            {
                return Err("invalid resource id, kind, port or validity interval".into());
            }
            this.0
                .entry(SocketAddr::new(ip, b.port))
                .or_default()
                .push(b);
        }
        Ok(this)
    }
    pub fn enrich(&self, e: &mut Event) {
        if self.0.is_empty() {
            return;
        }
        let Some(endpoint) = e
            .resources
            .iter()
            .find(|r| r.kind == "target")
            .and_then(|r| r.id.parse::<SocketAddr>().ok())
        else {
            return;
        };
        let Some(candidates) = self.0.get(&endpoint) else {
            return;
        };
        let Some(at) = e.utc else {
            e.binding_status = "unknown_time".into();
            return;
        };
        let mut matches = candidates.iter().filter(|b| {
            b.valid_from.is_none_or(|t| at >= t)
                && b.valid_to.is_none_or(|t| at < t)
                && (b.account.is_empty() || b.account == e.account)
                && (b.region.is_empty() || b.region == e.region)
                && (b.target_group.is_empty()
                    || e.resources
                        .iter()
                        .any(|r| r.kind == "target_group" && r.id == b.target_group))
                && (b.environment.is_empty()
                    || e.tags.get("env").is_none_or(|env| env == &b.environment))
        });
        let Some(b) = matches.next() else {
            e.binding_status = "no_match".into();
            return;
        };
        if matches.next().is_some() {
            e.binding_status = "ambiguous".into();
            return;
        }
        let tags = [
            ("env", &b.environment),
            ("service", &b.name),
            ("version", &b.version),
        ];
        if tags
            .iter()
            .any(|(k, v)| !v.is_empty() && e.tags.get(*k).is_some_and(|s| s != *v))
            || b.kind == "ecs_task" && !e.task_id.is_empty() && b.id != e.task_id
        {
            e.binding_status = "conflict".into();
            return;
        }
        for (key, value) in tags {
            if !value.is_empty() {
                e.tags.insert(key.into(), value.clone());
            }
        }
        e.binding_status = "explicit".into();
        e.reference(&b.kind, &b.id, "backend", "explicit");
        if b.kind == "ecs_task" {
            e.task_id = b.id.clone()
        }
    }
}
