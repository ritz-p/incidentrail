//! The only command that invokes AWS. Keep CLI arguments separate from the shell.
use chrono::DateTime;
use serde_json::{Value, json};
use std::{
    fs::OpenOptions,
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

#[derive(clap::Args)]
pub struct Args {
    /// CloudWatch log group (one source per export)
    #[arg(
        long,
        required_unless_present = "resource",
        conflicts_with = "resource"
    )]
    log_group: Option<String>,
    #[arg(long, requires = "log_group")]
    stream_prefix: Option<String>,
    /// CloudTrail ResourceName
    #[arg(long, required_unless_present = "log_group")]
    resource: Option<String>,
    #[arg(long)]
    region: String,
    #[arg(long)]
    profile: Option<String>,
    /// Inclusive RFC 3339 timestamp
    #[arg(long)]
    from: String,
    /// Exclusive RFC 3339 timestamp
    #[arg(long)]
    to: String,
    /// Without this flag the command never contacts AWS or writes a file
    #[arg(long, requires = "output")]
    execute: bool,
    /// New private JSONL file
    #[arg(short, long)]
    output: Option<PathBuf>,
    #[arg(long, default_value_t = 1000)]
    max_items: usize,
}
fn plan(a: &Args) -> Result<Vec<String>, String> {
    let parse =
        |s: &str| DateTime::parse_from_rfc3339(s).map_err(|_| "expected RFC 3339 time with offset");
    let (start, end) = (parse(&a.from)?, parse(&a.to)?);
    if start >= end || start.timestamp() < 0 || !(1..=10000).contains(&a.max_items) {
        return Err("invalid time range or --max-items (1..10000)".into());
    }
    for arg in [
        Some(&a.region),
        a.profile.as_ref(),
        a.log_group.as_ref(),
        a.stream_prefix.as_ref(),
        a.resource.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        if arg.trim().is_empty()
            || arg.starts_with('-')
            || arg.chars().any(char::is_control)
            || arg.contains("://")
        {
            return Err("invalid AWS selector".into());
        }
    }
    let mut args: Vec<String> = if let Some(group) = &a.log_group {
        if [start, end]
            .iter()
            .any(|t| t.timestamp_subsec_nanos() % 1_000_000 != 0)
        {
            return Err("use millisecond precision for CloudWatch".into());
        }
        let mut list = vec![
            "logs".into(),
            "filter-log-events".into(),
            "--log-group-name".into(),
            group.clone(),
            "--start-time".into(),
            start.timestamp_millis().to_string(),
            "--end-time".into(),
            (end.timestamp_millis() - 1).to_string(),
        ];
        if let Some(prefix) = &a.stream_prefix {
            list.extend(["--log-stream-name-prefix".into(), prefix.clone()])
        }
        list
    } else {
        if start.timestamp_subsec_nanos() != 0 || end.timestamp_subsec_nanos() != 0 {
            return Err("use whole seconds for CloudTrail".into());
        }
        vec![
            "cloudtrail".into(),
            "lookup-events".into(),
            "--lookup-attributes".into(),
            json!([{"AttributeKey":"ResourceName","AttributeValue":a.resource}]).to_string(),
            "--start-time".into(),
            start.timestamp().to_string(),
            "--end-time".into(),
            (end.timestamp() - 1).to_string(),
        ]
    };
    args.extend([
        "--region".into(),
        a.region.clone(),
        "--no-cli-pager".into(),
        "--output".into(),
        "json".into(),
        "--max-items".into(),
        a.max_items.to_string(),
    ]);
    if let Some(profile) = &a.profile {
        args.extend(["--profile".into(), profile.clone()])
    }
    Ok(args)
}
fn fetch(args: &[String]) -> Result<Vec<u8>, String> {
    const LIMIT: u64 = 64 * 1024 * 1024;
    let mut child = Command::new("aws")
        .args(args)
        .env("AWS_CLI_AUTO_PROMPT", "off")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| "cannot start AWS CLI v2")?;
    let mut data = Vec::new();
    let read = child
        .stdout
        .take()
        .unwrap()
        .take(LIMIT + 1)
        .read_to_end(&mut data);
    if read.is_err() || data.len() > LIMIT as usize {
        let _ = child.kill();
        let _ = child.wait();
        return Err("AWS export failed or exceeded 64 MiB, narrow the time range".into());
    }
    if !child.wait().is_ok_and(|s| s.success()) {
        return Err("AWS CLI failed, check credentials, scope and read permissions".into());
    }
    Ok(data)
}
fn execute(
    a: Args,
    request: impl FnOnce(&[String]) -> Result<Vec<u8>, String>,
) -> Result<u8, String> {
    let args = plan(&a)?;
    if !a.execute {
        println!(
            "{}",
            json!({"dry_run":true,"operation":args[1],"from":a.from,"to_exclusive":a.to,"region":a.region,"max_items":a.max_items})
        );
        return Ok(0);
    }
    let p = a.output.ok_or("missing output file")?;
    if p.exists() || p.extension().is_none_or(|x| x != "jsonl") {
        return Err("use a new private .jsonl file".into());
    }
    let value: Value = serde_json::from_slice(&request(&args)?).map_err(|_| "invalid AWS JSON")?;
    if ["NextToken", "nextToken"]
        .iter()
        .any(|k| value[k].as_str().is_some_and(|s| !s.is_empty()))
    {
        return Err("incomplete response, reduce the interval or increase --max-items".into());
    }
    let key = if a.log_group.is_some() {
        "events"
    } else {
        "Events"
    };
    let rows = value[key].as_array().ok_or("missing AWS event list")?;
    if rows.is_empty() {
        return Err("no events in selected window".into());
    }
    if rows.len() > a.max_items
        || rows
            .iter()
            .any(|e| !e.is_object() || e.to_string().len() + 1 > 1024 * 1024)
    {
        return Err("invalid or oversized AWS records".into());
    }
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut out = opts.open(p).map_err(|_| "cannot create private export")?;
    for row in rows {
        writeln!(out, "{row}").map_err(|_| "write failed, discard partial export")?
    }
    eprintln!("private AWS records written: {}", rows.len());
    Ok(0)
}
pub fn run(a: Args) -> Result<u8, String> {
    execute(a, fetch)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args() -> Args {
        Args {
            region: "us-west-2".into(),
            log_group: Some("/demo/orders".into()),
            resource: None,
            stream_prefix: Some("prod".into()),
            from: "2026-01-01T00:00:00Z".into(),
            to: "2026-01-01T00:00:01Z".into(),
            profile: None,
            execute: false,
            output: None,
            max_items: 10,
        }
    }
    #[test]
    fn no_network_by_default_and_closed_bounds() {
        assert_eq!(
            execute(args(), |_| panic!("dry run must not call AWS")),
            Ok(0)
        );
        let mut a = args();
        let plan1 = plan(&a).unwrap();
        assert!(plan1.contains(&"1767225600999".into()));
        a.log_group = None;
        a.stream_prefix = None;
        a.resource = Some("demo".into());
        assert!(plan(&a).unwrap().contains(&"1767225600".into()));
        a.from = a.to.clone();
        assert!(plan(&a).is_err());
    }
    #[test]
    fn partial_pages_never_look_complete() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "incidentrail-collect-{}-{nonce}.jsonl",
            std::process::id()
        ));
        let make = || Args {
            execute: true,
            output: Some(path.clone()),
            ..args()
        };
        assert!(
            execute(make(), |_| Ok(
                br#"{"events":[{}],"NextToken":"more"}"#.to_vec()
            ))
            .is_err()
        );
        assert!(!path.exists());
        execute(make(), |_| {
            Ok(
                br#"{"events":[{"message":"demo","timestamp":1767225600000,"logStreamName":"x"}]}"#
                    .to_vec(),
            )
        })
        .unwrap();
        assert!(execute(make(), |_| panic!("no overwrite")).is_err());
        let r = incidentrail::analyze_bytes(
            "a.jsonl",
            &std::fs::read(&path).unwrap(),
            Default::default(),
            1,
        )
        .unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(r.events[0].format, "cloudwatch");
    }
}
