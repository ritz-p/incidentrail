//! A resource may occur in several roles in the same observation.
//! Keys are assigned only for retained events and are local to the report.
use crate::Event;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ResourceRef {
    pub key: String,
    pub kind: String,
    pub id: String,
    pub role: String,
    pub evidence: String,
}

impl Event {
    pub fn reference(&mut self, kind: &str, id: &str, role: &str, evidence: &str) {
        if matches!(id.trim(), "" | "-" | "unknown" | "null")
            || self
                .resources
                .iter()
                .any(|r| r.kind == kind && r.id == id && r.role == role)
        {
            return;
        }
        self.resources.push(ResourceRef {
            kind: kind.into(),
            id: id.into(),
            role: role.into(),
            evidence: evidence.into(),
            ..Default::default()
        });
    }
    pub(crate) fn collect_refs(&mut self) {
        let kind = match self.format.as_str() {
            "alb" => "alb",
            "nlb" => "nlb",
            "ecs" => "ecs_service",
            "rds" => "rds",
            "elasticache" => "elasticache",
            "apigateway" => "api_gateway",
            _ if self.resource_type.is_empty() => "resource",
            _ => &self.resource_type,
        }
        .to_owned();
        self.reference(&kind, &self.resource.clone(), "primary", "observed");
        self.reference("ecs_task", &self.task_id.clone(), "task", "observed");
        self.reference(
            "container",
            &self.container_id.clone(),
            "container",
            "observed",
        );
    }
}

#[derive(Default)]
pub(crate) struct Catalog(HashMap<Vec<String>, String>);
impl Catalog {
    pub fn assign(&mut self, e: &mut Event) {
        let group = e
            .resources
            .iter()
            .find(|r| r.kind == "target_group")
            .map(|r| &r.id)
            .unwrap_or(&e.resource)
            .clone();
        for r in &mut e.resources {
            let identity = vec![
                e.tags.get("env").cloned().unwrap_or_default(),
                e.account.clone(),
                e.region.clone(),
                match r.kind.as_str() {
                    "target" => group.clone(),
                    "ecs_service" => e.tags.get("cluster").cloned().unwrap_or_default(),
                    _ => String::new(),
                },
                r.kind.clone(),
                r.id.clone(),
            ];
            let n = self.0.len() + 1;
            r.key = self
                .0
                .entry(identity)
                .or_insert_with(|| format!("r{n:04}"))
                .clone();
        }
    }
}
