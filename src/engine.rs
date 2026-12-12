use crate::{
    Event, InputOptions, Issue,
    analysis::{self, AnalysisConfig},
    input,
    privacy::Mask,
};
use chrono::{DateTime, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{io::Read, time::Instant};

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub title: String,
    pub summary: String,
    pub timezone: String,
    pub input_timezone: String,
    pub mask: Vec<String>,
    pub mask_keys: Vec<String>,
    pub mask_patterns: Vec<String>,
    pub files: Vec<FileRule>,
    pub resources: Vec<crate::bindings::Binding>,
    pub rules: Vec<Rule>,
    pub analysis: AnalysisConfig,
}
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileRule {
    pub parser: String,
    pub env: String,
    pub account: String,
    pub region: String,
    pub suffix: String,
    pub format: String,
    pub timezone: String,
    pub offset_ms: i64,
    pub offset_seconds: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    pub pattern: String,
    pub kind: String,
    pub service: Option<String>,
    pub status: Option<u16>,
    pub severity: Option<String>,
}
#[derive(Default)]
pub struct Select {
    pub account: String,
    pub region: String,
    pub env: String,
    pub from: Option<DateTime<Utc>>,
    pub to: Option<DateTime<Utc>>,
    pub search: String,
    pub service: String,
    pub severity: String,
    pub kind: String,
    pub resource: String,
    pub errors: bool,
    pub changes: bool,
    pub deploys: bool,
}
impl Select {
    fn keep(&self, e: &Event) -> bool {
        (self.from.is_none_or(|f| e.utc.is_some_and(|t| t >= f)))
            && (self.to.is_none_or(|f| e.utc.is_some_and(|t| t <= f)))
            && (self.service.is_empty() || e.service.eq_ignore_ascii_case(&self.service))
            && (self.account.is_empty() || self.account == e.account)
            && (self.region.is_empty() || self.region == e.region)
            && (self.env.is_empty() || e.tags.get("env") == Some(&self.env))
            && (self.resource.is_empty()
                || e.resource == self.resource
                || e.resources.iter().any(|r| r.id == self.resource))
            && (self.severity.is_empty() || e.severity.eq_ignore_ascii_case(&self.severity))
            && (self.kind.is_empty() || e.kind == self.kind)
            && (!self.errors || analysis::is_error(e))
            && (!self.changes || analysis::is_change(e))
            && (!self.deploys || e.kind.starts_with("deploy_") || e.kind == "rollback")
            && (self.search.is_empty()
                || e.raw.to_lowercase().contains(&self.search)
                || e.message.to_lowercase().contains(&self.search))
    }
}
#[derive(Default, Serialize)]
pub struct FileInfo {
    pub source: String,
    pub format: String,
    pub confidence: u8,
    pub records: u64,
    pub failed: u64,
}
#[derive(Default, Serialize)]
pub struct Report {
    pub title: String,
    pub summary: String,
    pub timezone: String,
    pub masked: bool,
    pub files: Vec<FileInfo>,
    pub total: u64,
    pub failed: u64,
    pub unknown: u64,
    pub selected: u64,
    pub duplicates: usize,
    pub truncated: bool,
    pub observed_requests: u64,
    pub observed_failures: u64,
    pub events: Vec<Event>,
    pub issues: Vec<Issue>,
    pub stats: Value,
}
pub struct Engine {
    pub report: Report,
    cfg: Config,
    filter: Select,
    max: usize,
    mask: Option<Mask>,
    patterns: Vec<Regex>,
    parsers: Vec<Option<Regex>>,
    remaining: usize,
    catalog: crate::resource::Catalog,
    inventory: crate::bindings::Inventory,
}
impl Engine {
    pub fn new(
        mut cfg: Config,
        mut filter: Select,
        max: usize,
        private: bool,
    ) -> Result<Self, String> {
        cfg.analysis.validate()?;
        let inventory = crate::bindings::Inventory::new(std::mem::take(&mut cfg.resources))?;
        if cfg.timezone.is_empty() {
            cfg.timezone = "UTC".into()
        }
        if cfg.timezone == "JST" {
            cfg.timezone = "Asia/Tokyo".into()
        }
        if cfg.timezone.parse::<chrono_tz::Tz>().is_err() {
            return Err("invalid display timezone (use an IANA name)".into());
        }
        if !cfg.input_timezone.is_empty() && !input::valid_zone(&cfg.input_timezone) {
            return Err("invalid input timezone".into());
        }
        for f in &cfg.files {
            if f.suffix.is_empty()
                || (!f.timezone.is_empty() && !input::valid_zone(&f.timezone))
                || (!f.format.is_empty() && !input::FORMATS.contains(&f.format.as_str()))
            {
                return Err("invalid file rule".into());
            }
        }
        if matches!((filter.from,filter.to),(Some(a),Some(b)) if a>b) {
            return Err("from exceeds to".into());
        }
        filter.search = filter.search.to_lowercase();
        let patterns = cfg
            .rules
            .iter()
            .map(|r| Regex::new(&r.pattern).map_err(|_| "invalid classification regex"))
            .collect::<Result<Vec<_>, _>>()?;
        let parsers = cfg
            .files
            .iter()
            .map(|file| {
                if file.parser.is_empty() {
                    return Ok(None);
                }
                let re = Regex::new(&file.parser).map_err(|_| "invalid file parser")?;
                if !matches!(file.format.as_str(), "" | "auto")
                    || !re.capture_names().flatten().any(|name| name == "timestamp")
                {
                    return Err(
                        "file parser requires a named timestamp capture and no explicit format",
                    );
                }
                Ok(Some(re))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let redactor = Mask::configured(
            std::mem::take(&mut cfg.mask),
            &cfg.mask_keys,
            &cfg.mask_patterns,
        )?;
        let mut mask = (!private).then_some(redactor);
        if cfg.title.is_empty() {
            cfg.title = "Incident timeline".into()
        }
        let mut title = cfg.title.clone();
        let mut summary = cfg.summary.clone();
        if let Some(m) = mask.as_mut() {
            title = m.text(&title);
            summary = m.text(&summary)
        }
        let report = Report {
            title,
            summary,
            timezone: cfg.timezone.clone(),
            masked: !private,
            ..Default::default()
        };
        Ok(Self {
            cfg,
            filter,
            patterns,
            parsers,
            max,
            mask,
            report,
            remaining: 64 * 1024 * 1024,
            catalog: Default::default(),
            inventory,
        })
    }
    pub fn ingest(&mut self, reader: impl Read, name: &str, forced: &str) -> Result<(), String> {
        self.ingest_to(reader, name, forced, None)
    }
    /// Deliver every selected, redacted observation without growing the detail vector.
    pub fn stream(
        &mut self,
        reader: impl Read,
        name: &str,
        forced: &str,
        mut sink: impl FnMut(Event) -> Result<(), String>,
    ) -> Result<(), String> {
        self.ingest_to(reader, name, forced, Some(&mut sink))
    }
    fn ingest_to(
        &mut self,
        reader: impl Read,
        name: &str,
        forced: &str,
        mut sink: Option<&mut dyn FnMut(Event) -> Result<(), String>>,
    ) -> Result<(), String> {
        let mut failure = None;
        let mut opt = InputOptions {
            timezone: self.cfg.input_timezone.clone(),
            ..Default::default()
        };
        let index = self
            .cfg
            .files
            .iter()
            .position(|f| name.ends_with(&f.suffix));
        let file_rule = index.map(|i| &self.cfg.files[i]);
        opt.parser = index.and_then(|i| self.parsers[i].clone());
        if let Some(f) = file_rule {
            if !f.timezone.is_empty() {
                opt.timezone = f.timezone.clone()
            }
            opt.offset_ms = f
                .offset_seconds
                .checked_mul(1000)
                .and_then(|n| n.checked_add(f.offset_ms))
                .ok_or("invalid correction")?;
            opt.format = f.format.clone();
        }
        if !forced.is_empty() {
            opt.parser = None;
            opt.format = forced.into()
        }
        let r = &mut self.report;
        let source = if r.masked {
            format!("F{:03}", r.files.len() + 1)
        } else {
            name.into()
        };
        let mut file = FileInfo {
            source: source.clone(),
            ..Default::default()
        };
        let detection = input::read(reader, name, &opt, |item| {
            if failure.is_some() {
                return;
            }
            let mut e = match item {
                Err(mut err) => {
                    file.failed += 1;
                    r.failed += 1;
                    if r.issues.len() < 1000 {
                        err.source = source.clone();
                        if let Some(m) = self.mask.as_mut() {
                            err.reason = m.text(&err.reason);
                            err.hint = m.text(&err.hint)
                        }
                        r.issues.push(err)
                    }
                    return;
                }
                Ok(e) => e,
            };
            r.total += 1;
            file.records += 1;
            e.id = r.total;
            e.source = source.clone();
            if e.utc.is_none() {
                r.unknown += 1;
                if r.issues.len() < 1000 {
                    r.issues.push(Issue {
                        source: source.clone(),
                        line: e.line,
                        reason: "missing, ambiguous or invalid time / zone".into(),
                        hint: "check timestamp or set input_timezone".into(),
                    })
                }
            }
            for (rule, regex) in self.cfg.rules.iter().zip(&self.patterns) {
                if rule.service.as_ref().is_none_or(|s| s == &e.service)
                    && rule.status.is_none_or(|s| Some(s) == e.status)
                    && regex.is_match(&e.message)
                {
                    e.kind = rule.kind.clone();
                    if let Some(s) = &rule.severity {
                        e.severity = s.clone()
                    }
                    break;
                }
            }
            analysis::classify(&mut e);
            if let Some(f) = file_rule {
                if e.account.is_empty() {
                    e.account = f.account.clone()
                }
                if e.region.is_empty() {
                    e.region = f.region.clone()
                }
                for (key, value) in [
                    ("env", &f.env),
                    ("account", &e.account),
                    ("region", &e.region),
                ] {
                    if !value.is_empty() {
                        e.tags.entry(key.into()).or_insert_with(|| value.clone());
                    }
                }
            }
            e.collect_refs();
            self.inventory.enrich(&mut e);
            if !self.filter.keep(&e) {
                return;
            }
            r.selected += 1;
            if let Some(s @ 100..=599) = e.status {
                r.observed_requests += 1;
                r.observed_failures += u64::from(s >= 400)
            }
            let cost = e.raw.len().saturating_mul(3) + 1024;
            if sink.is_none()
                && (r.truncated || r.events.len() >= self.max || cost > self.remaining)
            {
                r.truncated = true;
                return;
            }
            if sink.is_none() {
                self.remaining -= cost;
            }
            self.catalog.assign(&mut e);
            if let Some(m) = self.mask.as_mut() {
                m.event(&mut e)
            }
            if let Some(out) = sink.as_mut() {
                failure = out(e).err()
            } else {
                r.events.push(e)
            }
        });
        file.format = detection.format;
        file.confidence = detection.confidence;
        r.files.push(file);
        failure.map_or(Ok(()), Err)
    }
    pub fn finish(mut self, dedup: bool, profile: bool) -> Report {
        let r = &mut self.report;
        // Browser workers have no std::time::Instant on wasm32-unknown-unknown.
        let clock = || (profile && !cfg!(target_arch = "wasm32")).then(Instant::now);
        let start = clock();
        sort(&mut r.events);
        if dedup {
            use std::collections::HashSet;
            let mut seen = HashSet::new();
            let count = r.events.len();
            r.events.retain(|e| {
                e.utc.is_none()
                    || seen.insert((e.utc, e.service.clone(), e.format.clone(), e.raw.clone()))
            });
            r.duplicates = count - r.events.len();
        }
        let mid = clock();
        crate::input::correlate_health(&mut r.events);
        r.stats = analysis::analyze(&r.events, &self.cfg.analysis);
        if let (Some(start), Some(mid)) = (start, mid) {
            eprintln!(
                "sort_dedup_ms={} analysis_ms={}",
                (mid - start).as_millis(),
                mid.elapsed().as_millis()
            )
        }
        self.report
    }
}
/// Same-instant ties follow the stable input ordinal. Unresolved times come last.
pub fn sort(events: &mut [Event]) {
    events.sort_by_key(|e| (e.utc.is_none(), e.utc, e.id))
}
