//! Offline incident reconstruction. Only the CLI traverses paths.
//!
//!     use incidentrail::engine::{Config,Engine,Select};
//!     let mut engine=Engine::new(Config::default(),Select::default(),500,true).unwrap();
//!     engine.ingest(&b"2026-12-13T00:00:00Z status=503\n"[..],"demo.log","text").unwrap();
//!     let report=engine.finish(false,false);
//!     assert_eq!(report.stats["failed"],1);
//!     assert!(report.stats["end"].is_null());
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    pub id: u64,
    pub source: String,
    pub line: u64,
    pub raw: String,
    pub original: String,
    pub utc: Option<DateTime<Utc>>,
    pub timezone: String,
    pub precision: String,
    pub offset_ms: i64,
    pub format: String,
    pub service: String,
    pub resource: String,
    pub resources: Vec<ResourceRef>,
    pub binding_status: String,
    pub tags: std::collections::BTreeMap<String, String>,
    pub resource_type: String,
    pub region: String,
    pub account: String,
    pub kind: String,
    pub severity: String,
    pub message: String,
    pub status: Option<u16>,
    pub latency_ms: Option<f64>,
    pub endpoint: String,
    pub request_id: String,
    pub trace_id: String,
    pub error_code: String,
    pub deployment_id: String,
    pub task_id: String,
    pub container_id: String,
    pub ingested: String,
    pub manual: bool,
    pub metadata: Value,
}
#[derive(Default, Debug, Clone, Serialize)]
pub struct Issue {
    pub source: String,
    pub line: u64,
    pub reason: String,
    pub hint: String,
}
#[derive(Default, Debug, Clone, Serialize)]
pub struct Detection {
    pub format: String,
    pub confidence: u8,
}
#[derive(Default, Debug, Clone)]
pub struct InputOptions {
    pub parser: Option<regex::Regex>,
    pub format: String,
    pub timezone: String,
    pub offset_ms: i64,
}
pub mod analysis;
pub mod bindings;
pub mod engine;
pub mod export;
pub mod input;
pub mod privacy;
mod resource;
pub use resource::ResourceRef;

/// Analyze an in-memory file without filesystem access. Masking is enabled.
/// For large native inputs prefer streaming via [engine::Engine::ingest].
pub fn analyze_bytes(
    name: &str,
    data: &[u8],
    config: engine::Config,
    max_events: usize,
) -> Result<engine::Report, String> {
    let mut engine = engine::Engine::new(config, engine::Select::default(), max_events, false)?;
    engine.ingest(data, name, "")?;
    Ok(engine.finish(false, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_api_defaults_to_masking() {
        let report = analyze_bytes(
            "synthetic.log",
            b"1700000000 peer=192.0.2.1\n",
            engine::Config::default(),
            5,
        )
        .unwrap();
        assert_eq!(report.events[0].message, "peer=IP_001");
        assert_eq!(report.files[0].source, "F001");
    }
}
