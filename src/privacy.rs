//! Apply the same substitutions before computing any report-derived fields.
use crate::Event;
use regex::{Captures, Regex};
use serde_json::Value;
use std::collections::HashMap;
pub struct Mask {
    keys: Vec<String>,
    patterns: Vec<(&'static str, Regex)>,
    literals: Vec<String>,
    aliases: HashMap<&'static str, HashMap<String, String>>,
}
impl Mask {
    pub fn configured(
        literals: Vec<String>,
        keys: &[String],
        patterns: &[String],
    ) -> Result<Self, String> {
        let mut mask = Self::new(literals);
        for key in keys {
            if key.trim().is_empty() {
                return Err("empty mask key".into());
            }
            mask.keys.push(key.to_lowercase());
            let re = Regex::new(&format!(
                r#"(?i)(?:^|[^\w]){}["']?\s*[:=]\s*(?:"(?:\\.|[^"\\])*"|'[^']*'|[^\s,;]+)"#,
                regex::escape(key)
            ))
            .map_err(|_| "invalid mask key")?;
            mask.patterns.insert(0, ("SECRET", re));
        }
        for pattern in patterns {
            let re = Regex::new(pattern).map_err(|_| "invalid mask pattern")?;
            if re.is_match("") {
                return Err("mask pattern must not match empty text".into());
            }
            mask.patterns.insert(0, ("CUSTOM", re));
        }
        Ok(mask)
    }
    pub fn new(mut literals: Vec<String>) -> Self {
        literals.retain(|s| !s.is_empty());
        literals.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let patterns=[
     ("SECRET",r#"(?i)\b(?:client[-_]?secret|private[-_]?key|refresh[-_]?token|x[-_]?auth[-_]?token|passphrase|pwd|api[-_]?secret)["']?\s*[:=]\s*(?:"(?:\\.|[^"\\])*"|'[^']*'|[^\r\n"}]+)"#),
     ("SECRET",r#"(?i)\b[a-z][a-z0-9+.-]*://[^\s/@]+:[^\s/@]+@"#),
     ("SECRET",r#"(?i)\b(?:authorization|proxy-authorization|(?:set-)?cookie|access[-_]?token|session[-_]?token|password|passwd|secret(?:accesskey)?|x-api-key|api_key|token|credential|accesskeyid)["']?\s*[:=]\s*(?:"(?:\\.|[^"\\])*"|'[^']*'|[^\r\n"}]+)"#),
     ("SECRET",r"(?i)\b(?:bearer|basic)\s+[^\s,;]+|\b(?:AKIA|ASIA)[A-Z0-9]{16}\b|\beyJ[\w-]+\.[\w-]+\.[\w-]+"),
     ("QUERY",r#"\?[^\s"'<>\\]+"#),
     ("ARN",r#"\barn:[\w-]+:[^"'\s,}\]]+"#),
     ("EMAIL",r"(?i)[a-z0-9_.+%-]+@[a-z0-9.-]+\.[a-z]{2,}"),
     ("IP",r"\b(?:\d{1,3}\.){3}\d{1,3}\b|(?i)(?:[a-f0-9]{0,4}:){2,7}[a-f0-9]{0,4}:[a-f0-9]{0,4}|(?:[a-f0-9]{1,4})?::[a-f0-9]{0,4}\b"),
     ("ACCOUNT",r"\b[0-9]{12}\b"),
     ("HOST",r"(?i)\b(?:[a-z0-9][a-z0-9-]*\.)+[a-z]{2,63}\b"),
     ("USER",r#"(?i)\b(?:username|user_name|user|principalid|resource(?:name|_id)?|bucketname|clustername|functionname)["']?\s*[:=]\s*["']?[^"',\s}]+"#)
    ].into_iter().map(|(k,s)|(k,Regex::new(s).unwrap())).collect();
        Self {
            keys: vec![],
            patterns,
            literals,
            aliases: HashMap::new(),
        }
    }
    fn alias(&mut self, tag: &'static str, s: &str) -> String {
        if s.is_empty() || s == "-" {
            return s.into();
        }
        let map = self.aliases.entry(tag).or_default();
        let n = map.len() + 1;
        map.entry(s.into())
            .or_insert_with(|| format!("{tag}_{n:03}"))
            .clone()
    }
    pub fn text(&mut self, s: &str) -> String {
        if s.is_empty() {
            return String::new();
        }
        let mut out = s.to_string();
        for i in 0..self.literals.len() {
            let lit = &self.literals[i];
            if out.contains(lit) {
                let lit = lit.clone();
                out = out.replace(&lit, &self.alias("CUSTOM", &lit))
            }
        }
        for (tag, re) in &self.patterns {
            let aliases = &mut self.aliases;
            if let std::borrow::Cow::Owned(new) = re.replace_all(&out, |c: &Captures| {
                let map = aliases.entry(tag).or_default();
                let n = map.len() + 1;
                map.entry(c[0].to_string())
                    .or_insert_with(|| format!("{tag}_{n:03}"))
                    .clone()
            }) {
                out = new
            }
        }
        out
    }
    fn value(&mut self, v: &mut Value) {
        match v {
            Value::Object(obj) => {
                for (k, mut x) in std::mem::take(obj) {
                    let key = k.to_ascii_lowercase().replace(['-', '_'], "");
                    let tag = if [
                        "token",
                        "secret",
                        "password",
                        "cookie",
                        "authorization",
                        "apikey",
                        "accesskey",
                        "credential",
                        "privatekey",
                        "passphrase",
                        "pwd",
                    ]
                    .iter()
                    .any(|s| key.contains(s))
                        || self.keys.contains(&k.to_lowercase())
                    {
                        Some("SECRET")
                    } else if ["username", "user", "principalid", "email"].contains(&key.as_str()) {
                        Some("USER")
                    } else if [
                        "resource",
                        "resourceid",
                        "resourcename",
                        "bucketname",
                        "functionname",
                        "clustername",
                        "logstreamname",
                        "loggroup",
                        "servicename",
                        "sourceidentifier",
                    ]
                    .contains(&key.as_str())
                    {
                        Some("RESOURCE")
                    } else if key.contains("account") {
                        Some("ACCOUNT")
                    } else {
                        None
                    };
                    if let Some(t) = tag {
                        let text = x
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| x.to_string());
                        x = Value::String(self.alias(
                            if t == "RESOURCE" && text.starts_with("arn:") {
                                "ARN"
                            } else {
                                t
                            },
                            &text,
                        ))
                    } else {
                        self.value(&mut x)
                    }
                    obj.insert(self.text(&k), x);
                }
            }
            Value::Array(a) => {
                for x in a {
                    self.value(x)
                }
            }
            Value::String(s) => {
                if s.trim_start().starts_with('{') {
                    if let Ok(mut item @ Value::Object(_)) = serde_json::from_str(s) {
                        self.value(&mut item);
                        *s = item.to_string();
                        return;
                    }
                }
                *s = self.text(s)
            }
            Value::Number(n) if n.to_string().len() == 12 => {
                *v = Value::String(self.alias("ACCOUNT", &n.to_string()))
            }
            _ => (),
        }
    }
    pub fn event(&mut self, e: &mut Event) {
        let original = e.resource.clone();
        e.resource = self.alias(
            if original.starts_with("arn:") {
                "ARN"
            } else {
                "RESOURCE"
            },
            &original,
        );
        e.account = self.alias("ACCOUNT", &e.account);
        for (key, value) in &mut e.tags {
            let alias = match key.as_str() {
                "account" => self.alias("ACCOUNT", value),
                "host" | "cluster" => self.alias("RESOURCE", value),
                _ if value == &original => e.resource.clone(),
                _ => self.text(value),
            };
            if matches!(key.as_str(), "host" | "cluster" | "account") && value.len() >= 3 {
                e.raw = e.raw.replace(value.as_str(), &alias);
                e.message = e.message.replace(value.as_str(), &alias);
            }
            *value = alias;
        }
        let mut structured = false;
        if let Ok(mut val @ (Value::Object(_) | Value::Array(_))) = serde_json::from_str(&e.raw) {
            self.value(&mut val);
            e.raw = val.to_string();
            structured = true;
        }
        self.value(&mut e.metadata);
        if matches!(e.format.as_str(), "csv" | "manual" | "nlb" | "cloudfront")
            && e.metadata.is_object()
            && !e.raw.trim_start().starts_with('{')
        {
            e.raw = e.metadata.to_string();
            structured = true
        }
        if !structured {
            e.raw = self.text(&e.raw)
        }
        for s in [&mut e.raw, &mut e.message, &mut e.endpoint, &mut e.service] {
            if !original.is_empty()
                && (s == &original || original.len() >= 3 && s.contains(&original))
            {
                *s = s.replace(&original, &e.resource)
            }
        }
        for s in [
            &mut e.message,
            &mut e.endpoint,
            &mut e.service,
            &mut e.request_id,
            &mut e.trace_id,
            &mut e.error_code,
            &mut e.deployment_id,
            &mut e.task_id,
            &mut e.container_id,
            &mut e.resource_type,
            &mut e.region,
            &mut e.ingested,
            &mut e.kind,
            &mut e.severity,
            &mut e.original,
            &mut e.timezone,
        ] {
            *s = self.text(s)
        }
        if e.metadata != Value::Null && original.len() >= 3 {
            let json = e.metadata.to_string().replace(&original, &e.resource);
            e.metadata = serde_json::from_str(&json).unwrap_or_default();
        }
        for r in &mut e.resources {
            let raw = std::mem::take(&mut r.id);
            let prefix = match r.kind.as_str() {
                "alb" => "ALB",
                "nlb" => "NLB",
                "target" => "TARGET",
                "target_group" => "TG",
                "ecs_task" => "TASK",
                "ecs_service" => "ECS",
                "container" => "CONTAINER",
                _ => "RESOURCE",
            };
            r.kind = self.text(&r.kind);
            r.id = self.alias(prefix, &raw);
            if r.kind == "target" && e.format == "alb" {
                e.metadata["target"] = Value::String(r.id.clone());
            }
            for field in [&mut e.task_id, &mut e.container_id] {
                if *field == raw {
                    *field = r.id.clone()
                }
            }
            if raw.len() >= 3 && raw != original {
                e.message = e.message.replace(&raw, &r.id);
                e.raw = e.raw.replace(&raw, &r.id);
            }
        }
    }
}
