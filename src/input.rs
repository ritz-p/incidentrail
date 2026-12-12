//! Bounded local input, format detection, and conversion to a common event.
mod changes;
mod platform;
pub(crate) use platform::correlate_health;
mod edge;
mod object;
mod plain;
mod tags;
mod telemetry;
mod time;
pub use time::{timestamp, valid_zone};

use crate::{Detection, Event, InputOptions, Issue};
use flate2::read::MultiGzDecoder;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read};

pub const FORMATS: &[&str] = &[
    "vpc_flow",
    "waf",
    "performance_insights",
    "kubernetes",
    "aws_health",
    "terraform",
    "github_actions",
    "otlp",
    "prometheus",
    "cloudwatch_metrics",
    "auto",
    "alb",
    "nlb",
    "cloudfront",
    "apigateway",
    "cloudtrail",
    "cloudwatch",
    "ecs",
    "json",
    "jsonl",
    "csv",
    "text",
    "manual",
    "access",
    "lambda",
    "docker",
    "journal",
    "rds",
    "elasticache",
];
const SAMPLE: u64 = 32 * 1024;
const LINE_LIMIT: usize = 1024 * 1024;
const DOC_LIMIT: usize = 16 * 1024 * 1024;
const IO_ERROR: &str = "input read or gzip integrity error";
const REPAIR: &str = "verify the original file and gzip checksum";
const CHECK: &str = "check the export format and record fields";

#[derive(Copy, Clone, PartialEq)]
enum Encoding {
    Document,
    JsonLines,
    Delimited(u8),
    Plain,
}

fn delimiter(header: &str) -> Option<u8> {
    b",\t;".iter().copied().find(|&delimiter| {
        header.contains(delimiter as char)
            && header.split(delimiter as char).any(|s| {
                let name = s.trim().trim_matches('"');
                object::TIMES.iter().any(|t| t.eq_ignore_ascii_case(name))
            })
    })
}

fn detect(sample: &str, name: &str, setting: &str) -> (Detection, Encoding) {
    let name = name.to_ascii_lowercase();
    let name = name.strip_suffix(".gz").unwrap_or(&name);
    let base = name.rsplit(['\\', '/']).next().unwrap_or(name);
    let mut lines = sample.lines().map(str::trim).filter(|s| !s.is_empty());
    let first = lines.next().unwrap_or("");
    let second = lines.next();
    let first_object = if first.starts_with(['{', '[']) {
        serde_json::from_str::<Value>(first).ok()
    } else {
        None
    };
    let json = first.starts_with(['{', '[']) && !plain::has_prefix(first);
    let del = delimiter(first);
    let is_csv = del.is_some() || base.ends_with(".csv") || base.ends_with(".tsv");
    let lines_ext = base.ends_with(".jsonl") || base.ends_with(".ndjson");
    let is_doc = base.ends_with(".json");
    let manual = base.starts_with("manual.") || base.starts_with("manual-");
    let forced = !matches!(setting, "auto" | "");
    let cloudfront = sample
        .lines()
        .take(8)
        .any(|s| edge::is_cloudfront(s.trim_start()));
    if !forced && platform::is_flow(first) {
        return (
            Detection {
                format: "vpc_flow".into(),
                confidence: 99,
            },
            Encoding::Plain,
        );
    }
    if !forced && cloudfront {
        return (
            Detection {
                format: "cloudfront".into(),
                confidence: 99,
            },
            Encoding::Plain,
        );
    }
    if !forced && edge::is_nlb(first) {
        return (
            Detection {
                format: "nlb".into(),
                confidence: 99,
            },
            Encoding::Plain,
        );
    }
    let explicit_json = forced
        && !matches!(
            setting,
            "alb" | "csv" | "access" | "text" | "manual" | "cloudwatch" | "lambda"
        );
    let delimited =
        Encoding::Delimited(del.unwrap_or(if base.ends_with(".tsv") { b'\t' } else { b',' }));
    let encoding = if matches!(
        setting,
        "alb" | "text" | "access" | "nlb" | "cloudfront" | "vpc_flow"
    ) {
        Encoding::Plain
    } else if setting == "csv" {
        delimited
    } else if setting == "jsonl" {
        Encoding::JsonLines
    } else if !explicit_json && !json && is_csv {
        delimited
    } else if explicit_json || json || lines_ext || is_doc {
        if lines_ext
            || second.is_some_and(|s| {
                first_object.is_some()
                    || (s.starts_with('{') && !first.ends_with(['[', ',', ':', '{']))
            })
        {
            Encoding::JsonLines
        } else {
            Encoding::Document
        }
    } else {
        Encoding::Plain
    };
    let (format, confidence) = if forced {
        (setting, 100)
    } else if manual {
        ("manual", 88)
    } else if matches!(encoding, Encoding::Delimited(_)) {
        ("csv", if del.is_some() { 95 } else { 60 })
    } else if matches!(encoding, Encoding::JsonLines | Encoding::Document) {
        let signature = first_object.as_ref().and_then(object::signature);
        if let Some(fmt) = first_object
            .as_ref()
            .and_then(telemetry::signature)
            .or_else(|| telemetry::probe(sample))
            .or_else(|| changes::probe(sample))
            .or_else(|| platform::probe(sample))
            .or(signature)
        {
            (fmt, 99)
        } else if sample.contains("\"Records\"") && sample.contains("\"eventTime\"") {
            ("cloudtrail", 97)
        } else if sample.contains("\"services\"") && sample.contains("\"events\"") {
            ("ecs", 97)
        } else if sample.contains("\"logEvents\"") || sample.contains("\"ingestionTime\"") {
            ("cloudwatch", 97)
        } else if sample.contains("\"httpMethod\"")
            && sample.contains("\"resourcePath\"")
            && (sample.contains("\"requestTimeEpoch\"") || sample.contains("\"requestTime\""))
        {
            ("apigateway", 95)
        } else if base.contains("cloudtrail") {
            ("cloudtrail", 70)
        } else if base.contains("cloudwatch") {
            ("cloudwatch", 70)
        } else if encoding == Encoding::JsonLines {
            ("jsonl", 90)
        } else {
            ("json", if json { 90 } else { 55 })
        }
    } else if plain::is_alb(first) {
        ("alb", 98)
    } else if plain::is_access(first) {
        ("access", 98)
    } else if base.contains("cloudwatch") {
        ("cloudwatch", 70)
    } else if plain::has_prefix(first) {
        ("text", 85)
    } else {
        ("text", 10)
    };
    (
        Detection {
            format: format.into(),
            confidence,
        },
        encoding,
    )
}

struct Import<'a> {
    source: &'a str,
    options: &'a InputOptions,
    emit: &'a mut dyn FnMut(Result<Event, Issue>),
    seen: bool,
}

impl Import<'_> {
    fn issue(&mut self, line: u64, reason: &str, hint: &str) {
        self.seen = true;
        (self.emit)(Err(Issue {
            source: self.source.into(),
            line,
            reason: reason.into(),
            hint: hint.into(),
        }))
    }

    fn send(&mut self, mut event: Event, line: u64, raw: String) {
        self.seen = true;
        object::normalize(&mut event, self.options);
        tags::normalize(&mut event);
        event.source = self.source.into();
        event.line = line;
        event.raw = raw;
        (self.emit)(Ok(event));
    }

    fn value(&mut self, v: &Value, parent: &Value, format: &str, line: u64, raw: Option<&str>) {
        let format = if matches!(self.options.format.as_str(), "" | "auto") && format != "manual" {
            object::signature(v).unwrap_or(format)
        } else {
            format
        };
        match object::from_value(v, parent, format) {
            Ok(event) => self.send(
                event,
                line,
                raw.map_or_else(|| v.to_string(), str::to_owned),
            ),
            Err(msg) => self.issue(line, msg, CHECK),
        }
    }

    fn json(&mut self, raw: &str, line: u64, format: &str) {
        let root = match serde_json::from_str::<Value>(raw) {
            Ok(v) => v,
            Err(e) => {
                self.issue(
                    line + e.line().saturating_sub(1) as u64,
                    "invalid or truncated JSON",
                    "check JSON syntax and line breaks; use JSONL for independent records",
                );
                return;
            }
        };
        if platform::import(self, &root, line, format) {
            return;
        }
        if changes::import(self, &root, line, format) {
            return;
        }
        if telemetry::import(self, &root, line, format) {
            return;
        }
        if let Some(services) = root["services"].as_array() {
            let mut ordinal = 0;
            for service in services {
                if let Some(events) = service["events"].as_array() {
                    for v in events {
                        self.value(v, service, "ecs", line + ordinal, None);
                        ordinal += 1;
                    }
                } else {
                    self.issue(line + ordinal, "missing ECS events array", CHECK);
                    ordinal += 1;
                }
            }
            if ordinal == 0 {
                self.issue(line, "no ECS events in input", CHECK)
            }
            return;
        }
        let array = root.as_array().or_else(|| {
            ["Records", "events", "Events", "logEvents"]
                .iter()
                .find_map(|k| root.get(k)?.as_array())
        });
        if let Some(items) = array {
            if items.is_empty() {
                self.issue(line, "empty event array", CHECK)
            }
            for (idx, v) in items.iter().enumerate() {
                self.value(v, &root, format, line + idx as u64, None);
            }
        } else if ["Records", "events", "Events", "logEvents", "services"]
            .iter()
            .any(|k| root.get(k).is_some())
        {
            self.issue(line, "expected an event array", CHECK);
        } else {
            self.value(&root, &Value::Null, format, line, Some(raw));
        }
    }

    fn document(&mut self, reader: impl Read, format: &str) {
        let mut data = Vec::new();
        if reader
            .take((DOC_LIMIT + 1) as u64)
            .read_to_end(&mut data)
            .is_err()
        {
            self.issue(1, IO_ERROR, REPAIR)
        } else if data.len() > DOC_LIMIT {
            self.issue(
                1,
                "JSON document exceeds 16 MiB",
                "split into smaller documents or convert to JSON Lines",
            )
        } else if let Ok(raw) = std::str::from_utf8(&data) {
            self.json(raw, 1, format);
        } else {
            self.issue(1, "invalid UTF-8", "convert the file to UTF-8")
        }
    }

    fn lines(&mut self, mut reader: impl BufRead, format: &str, encoding: Encoding) {
        let mut line = 0;
        let mut buf = Vec::new();
        let mut pending: Option<(Event, u64, String)> = None;
        let mut headers = None;
        let mut cloudfront = edge::CloudFront::default();
        let mut flow = platform::Flow::default();
        'records: loop {
            let start = line + 1;
            buf.clear();
            let mut quoted = false;
            loop {
                let remaining = (LINE_LIMIT + 1 - buf.len()) as u64;
                let previous = buf.len();
                match reader.by_ref().take(remaining).read_until(b'\n', &mut buf) {
                    Err(_) => {
                        self.issue(start, IO_ERROR, REPAIR);
                        break 'records;
                    }
                    Ok(0) => {
                        if !buf.is_empty() {
                            self.issue(start, "unclosed quoted CSV field", CHECK)
                        }
                        break 'records;
                    }
                    Ok(_) => line += 1,
                }
                if buf.len() > LINE_LIMIT {
                    self.issue(
                        start,
                        "record exceeds 1 MiB",
                        "split the record or shorten oversized fields",
                    );
                    if matches!(encoding, Encoding::Delimited(_)) {
                        return;
                    }
                    if !buf.ends_with(b"\n") && reader.skip_until(b'\n').is_err() {
                        self.issue(start, IO_ERROR, REPAIR);
                        return;
                    }
                    break;
                }
                if matches!(encoding, Encoding::Delimited(_)) {
                    quoted ^= buf[previous..].iter().filter(|&&b| b == b'"').count() % 2 != 0;
                    if quoted {
                        continue;
                    }
                }
                break;
            }
            if buf.len() > LINE_LIMIT {
                continue;
            }
            let Ok(raw) = std::str::from_utf8(&buf) else {
                self.issue(start, "invalid UTF-8", "convert the file to UTF-8");
                continue;
            };
            let raw = raw.trim_end_matches(['\r', '\n']);
            let s = raw.trim();
            if s.is_empty() {
                continue;
            }
            match encoding {
                Encoding::Plain if self.options.parser.is_some() => {
                    let parser = self.options.parser.as_ref().unwrap();
                    let Some(groups) = parser.captures(raw) else {
                        self.issue(
                            start,
                            "custom parser did not match",
                            "check the file suffix and named capture pattern",
                        );
                        continue;
                    };
                    let v: Value = parser
                        .capture_names()
                        .flatten()
                        .filter_map(|key| groups.name(key).map(|m| (key, Value::from(m.as_str()))))
                        .collect();
                    self.value(&v, &Value::Null, "custom", start, Some(raw));
                }
                Encoding::JsonLines => self.json(raw, start, format),
                Encoding::Delimited(delimiter) => {
                    self.csv(raw, start, format, delimiter, &mut headers)
                }
                Encoding::Plain if format == "vpc_flow" => match flow.parse(s) {
                    Ok(Some(mut event)) => {
                        let projection = std::mem::take(&mut event.raw);
                        self.send(event, start, projection)
                    }
                    Ok(None) => (),
                    Err(msg) => self.issue(start, msg, CHECK),
                },
                Encoding::Plain if format == "cloudfront" => match cloudfront.parse(raw) {
                    Ok(Some(event)) => self.send(event, start, raw.into()),
                    Ok(None) => (),
                    Err(msg) => self.issue(
                        start,
                        msg,
                        "use a tab-delimited CloudFront standard export with #Fields",
                    ),
                },
                Encoding::Plain if format == "nlb" => match edge::nlb(s) {
                    Ok(event) => self.send(event, start, raw.into()),
                    Err(msg) => {
                        self.issue(start, msg, "check the NLB TLS version and column count")
                    }
                },
                Encoding::Plain => {
                    if plain::continuation(raw) && !plain::has_prefix(s) {
                        if let Some((event, _, record)) = pending.as_mut() {
                            if record.len() + raw.len() + 1 > LINE_LIMIT {
                                self.issue(
                                    start,
                                    "stack trace exceeds 1 MiB",
                                    "split long stack traces",
                                );
                            } else {
                                record.push('\n');
                                record.push_str(raw);
                                event.message.push('\n');
                                event.message.push_str(raw);
                            }
                            continue;
                        }
                    }
                    if let Some((event, line, record)) = pending.take() {
                        self.send(event, line, record)
                    }
                    match plain::event(s, format) {
                        Ok(event) => pending = Some((event, start, raw.into())),
                        Err(reason) => self.issue(start, reason, CHECK),
                    }
                }
                Encoding::Document => unreachable!(),
            }
        }
        if let Some((event, line, record)) = pending {
            self.send(event, line, record)
        }
    }

    fn csv(
        &mut self,
        raw: &str,
        line: u64,
        format: &str,
        delimiter: u8,
        headers: &mut Option<csv::StringRecord>,
    ) {
        let row = if raw.contains('"') {
            let mut reader = csv::ReaderBuilder::new()
                .has_headers(false)
                .delimiter(delimiter)
                .from_reader(raw.as_bytes());
            let Some(Ok(row)) = reader.records().next() else {
                self.issue(line, "invalid CSV record", CHECK);
                return;
            };
            row
        } else {
            raw.split(delimiter as char).collect()
        };
        if let Some(head) = headers {
            if row.len() != head.len() {
                self.issue(line, "CSV column count does not match header", CHECK);
                return;
            }
            let record: Value = head
                .iter()
                .zip(&row)
                .map(|(k, v)| {
                    let key = object::TIMES
                        .iter()
                        .find(|&&t| k.eq_ignore_ascii_case(t))
                        .copied()
                        .unwrap_or(k);
                    (key, Value::from(v))
                })
                .collect();
            match object::from_value(&record, &Value::Null, format) {
                Ok(mut event) => {
                    event.metadata = record;
                    self.send(event, line, raw.into());
                }
                Err(msg) => self.issue(line, msg, CHECK),
            }
        } else {
            let mut names = std::collections::BTreeSet::new();
            if row.iter().any(|name| {
                name.trim().is_empty() || !names.insert(name.trim().to_ascii_lowercase())
            }) {
                self.issue(line, "empty or duplicate CSV column", CHECK);
                *headers = Some(csv::StringRecord::new());
            } else {
                *headers = Some(row.iter().map(str::trim).collect());
            }
        }
    }

    fn stream(&mut self, mut reader: impl Read) -> Detection {
        let mut sample = Vec::new();
        if reader
            .by_ref()
            .take(SAMPLE)
            .read_to_end(&mut sample)
            .is_err()
        {
            self.issue(1, IO_ERROR, REPAIR);
            return Detection::default();
        }
        let sample = sample.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&sample);
        let setting = self.options.format.to_ascii_lowercase();
        if !setting.is_empty() && !FORMATS.contains(&setting.as_str()) {
            self.issue(1, "unsupported format", CHECK);
            return Detection::default();
        }
        let (detection, encoding) = if self.options.parser.is_some() {
            (
                Detection {
                    format: "custom".into(),
                    confidence: 100,
                },
                Encoding::Plain,
            )
        } else {
            detect(&String::from_utf8_lossy(sample), self.source, &setting)
        };
        let data = sample.chain(reader);
        match encoding {
            Encoding::Document => self.document(data, &detection.format),
            _ => self.lines(BufReader::new(data), &detection.format, encoding),
        }
        detection
    }
}

/// Parse a local reader, including concatenated gzip members. The callback receives
/// events and diagnostics as they become available. Unknown timestamps remain None.
pub fn read<R: Read>(
    mut reader: R,
    source: &str,
    options: &InputOptions,
    mut emit: impl FnMut(Result<Event, Issue>),
) -> Detection {
    let mut import = Import {
        source,
        options,
        emit: &mut emit,
        seen: false,
    };
    let mut magic = Vec::new();
    if reader.by_ref().take(2).read_to_end(&mut magic).is_err() {
        import.issue(1, IO_ERROR, REPAIR);
        return Detection::default();
    }
    let data = magic.as_slice().chain(reader);
    let result = if magic == [0x1f, 0x8b] || source.to_ascii_lowercase().ends_with(".gz") {
        import.stream(MultiGzDecoder::new(data))
    } else {
        import.stream(data)
    };
    if !import.seen {
        import.issue(1, "empty input or missing records", CHECK)
    }
    result
}
