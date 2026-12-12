use clap::{Args, Parser, Subcommand};
use incidentrail::{
    engine::{Config, Engine, Select},
    export, input,
};
use serde_json::json;
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

mod collect_aws;
mod inventory;
mod pdf;
mod sample;
mod streaming;
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Plan or explicitly execute a read-only CloudWatch Logs or CloudTrail export
    Collect(collect_aws::Args),
    /// Build private resource bindings from saved AWS CLI snapshots
    Inventory(inventory::Args),
    /// Follow a local line-oriented log, printing masked JSON Lines
    Tail(streaming::Tail),
    /// Merge all selected events to a new UTC-sorted JSON Lines file using disk runs
    Sort(streaming::Sort),
    /// Merge logs into an offline report
    Analyze(Logs),
    /// Show formats, confidence and record counts
    Inspect(Logs),
    /// Check every record. Exit 3 on parse errors or unresolved times
    Validate(Logs),
    /// Print the merged timeline to stdout
    Timeline(Logs),
    /// Print JSON metrics to stdout
    Summary(Logs),
    /// Write a starter TOML configuration
    Init {
        #[arg(default_value = "incidentrail.toml")]
        path: PathBuf,
    },
    /// Generate synthetic logs and separate ground truth
    Sample {
        #[arg(default_value = "sample")]
        path: PathBuf,
        /// 1..20 or all
        #[arg(long, default_value = "1")]
        scenario: String,
        /// Stream N benchmark lines instead
        #[arg(long)]
        rows: Option<u64>,
    },
}
#[derive(Args)]
struct Logs {
    /// Files, recursive directories, or - for stdin
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    /// New file, format prefix for multiple outputs, or - for stdout
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Initial HTML and PDF language, and Markdown/postmortem language
    #[arg(long, default_value="ja", value_parser=["ja","en"])]
    language: String,
    /// Comma-separated html,pdf,markdown,postmortem,json,csv,svg
    #[arg(long, value_delimiter = ',')]
    format: Vec<String>,
    #[arg(long)]
    config: Option<PathBuf>,
    /// Override auto-detection for all inputs
    #[arg(long, default_value = "")]
    input_format: String,
    /// IANA display zone and zone for naive CLI bounds
    #[arg(long)]
    timezone: Option<String>,
    /// Fallback only for missing source zones
    #[arg(long)]
    input_timezone: Option<String>,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    from: Option<String>,
    #[arg(long)]
    to: Option<String>,
    #[arg(long, default_value = "")]
    service: String,
    /// Exact account ID before masking
    #[arg(long, default_value = "")]
    account: String,
    #[arg(long, default_value = "")]
    region: String,
    #[arg(long, default_value = "")]
    env: String,
    #[arg(long, default_value = "")]
    severity: String,
    #[arg(long, default_value = "")]
    resource: String,
    #[arg(long, default_value = "")]
    kind: String,
    #[arg(long, default_value = "")]
    search: String,
    #[arg(long)]
    errors: bool,
    #[arg(long)]
    changes: bool,
    #[arg(long)]
    deploys: bool,
    /// Collapse identical timestamped records before analysis
    #[arg(long)]
    dedup: bool,
    /// Upper bound on detailed events (additional byte limit applies)
    #[arg(long, default_value_t = 25000)]
    max_events: usize,
    /// Private use only. Includes original paths and secrets
    #[arg(long)]
    no_mask: bool,
    /// Extra literal to redact, repeatable
    #[arg(long)]
    mask: Vec<String>,
    /// Print a limited secondary review of output to stderr
    #[arg(long)]
    review: bool,
    #[arg(short, long)]
    verbose: bool,
    #[arg(short, long)]
    quiet: bool,
    #[arg(long)]
    profile: bool,
}
fn save(path: &Path, data: &str) -> Result<(), String> {
    if path == Path::new("-") {
        io::stdout()
            .lock()
            .write_all(data.as_bytes())
            .map_err(|_| "stdout failed")?
    } else {
        File::create_new(path)
            .map_err(|_| "cannot create output (choose a new file)")?
            .write_all(data.as_bytes())
            .map_err(|_| "output write failed")?
    }
    Ok(())
}
fn collect(path: &Path, paths: &mut Vec<PathBuf>) -> io::Result<()> {
    if path == Path::new("-") {
        paths.push(path.to_owned());
        return Ok(());
    }
    let meta = path.symlink_metadata()?;
    if meta.is_symlink() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if meta.is_dir() {
        for entry in path.read_dir()? {
            let e = entry?;
            if !e.file_type()?.is_symlink() {
                collect(&e.path(), paths)?
            }
        }
    } else if meta.is_file() {
        paths.push(path.to_owned())
    }
    Ok(())
}
fn run(a: Logs, mode: &str) -> Result<u8, String> {
    let start = Instant::now();
    let mut cfg: Config = if let Some(p) = a.config {
        toml::from_str(&fs::read_to_string(p).map_err(|_| "cannot read config")?)
            .map_err(|e| format!("invalid config at byte {:?}", e.span()))?
    } else {
        Config::default()
    };
    if let Some(s) = a.timezone {
        cfg.timezone = s
    }
    if cfg.timezone.is_empty() {
        cfg.timezone = "UTC".into()
    }
    if let Some(s) = a.input_timezone {
        cfg.input_timezone = s
    }
    if let Some(s) = a.title {
        cfg.title = s
    }
    cfg.mask.extend(a.mask);
    let formats = if !a.format.is_empty() {
        a.format
    } else if mode == "analyze" {
        vec![
            a.output
                .as_ref()
                .and_then(|p| p.extension())
                .and_then(|x| x.to_str())
                .unwrap_or("html")
                .to_lowercase(),
        ]
    } else {
        vec![mode.to_owned()]
    };
    if !a.input_format.is_empty() && !input::FORMATS.contains(&a.input_format.as_str()) {
        return Err(format!("expected one of {}", input::FORMATS.join(", ")));
    }
    if mode != "analyze" && formats != [mode] {
        return Err("--format is for analyze".into());
    }
    if mode == "analyze"
        && formats.iter().any(|f| {
            !matches!(
                f.as_str(),
                "html" | "pdf" | "markdown" | "md" | "postmortem" | "json" | "csv" | "svg"
            )
        })
    {
        return Err("expected html,pdf,markdown,postmortem,json,csv,svg".into());
    }
    let limit = if matches!(mode, "inspect" | "validate") {
        0
    } else {
        a.max_events
    };
    let bound = |s: Option<String>| {
        s.map(|s| input::timestamp(&s, &cfg.timezone, 0).map(|t| t.0))
            .transpose()
    };
    let filter = Select {
        env: a.env,
        account: a.account,
        region: a.region,
        from: bound(a.from)?,
        to: bound(a.to)?,
        service: a.service,
        search: a.search,
        resource: a.resource,
        severity: a.severity,
        kind: a.kind,
        errors: a.errors,
        changes: a.changes,
        deploys: a.deploys,
    };
    let mut engine = Engine::new(cfg, filter, limit, a.no_mask)?;
    let mut paths = vec![];
    for p in &a.inputs {
        collect(p, &mut paths).map_err(|_| "cannot read input path or symlink")?
    }
    paths.sort();
    paths.dedup();
    if paths.is_empty() {
        return Err("no input files".into());
    }
    let destinations = formats
        .iter()
        .map(|f| {
            let ext = match f.as_str() {
                "markdown" => "md",
                "postmortem" => "postmortem.md",
                s => s,
            };
            let mut p = a.output.clone().unwrap_or_else(|| {
                if mode == "analyze" {
                    PathBuf::from("report").with_extension(ext)
                } else {
                    "-".into()
                }
            });
            if formats.len() > 1 && p != Path::new("-") {
                p.set_extension(ext);
            }
            p
        })
        .collect::<Vec<_>>();
    for (i, p) in destinations.iter().enumerate() {
        if formats[i] == "pdf" && p == Path::new("-") {
            return Err("choose a new file for PDF output".into());
        }
        if (p != Path::new("-") && p.exists()) || destinations[..i].contains(p) {
            return Err(
                "output already exists or duplicates another output; choose a new path".into(),
            );
        }
    }
    if a.no_mask && !a.quiet {
        eprintln!("WARNING: unmasked private data")
    }
    let profile = a.profile && !a.quiet;
    for (i, p) in paths.iter().enumerate() {
        if a.verbose && !a.quiet {
            eprintln!("[{}/{}] reading F{:03}", i + 1, paths.len(), i + 1)
        }
        let reader: Box<dyn Read> = if p == Path::new("-") {
            Box::new(io::stdin().lock())
        } else {
            Box::new(File::open(p).map_err(|_| "cannot open input")?)
        };
        engine.ingest(reader, &p.to_string_lossy(), &a.input_format)?;
    }
    if profile {
        eprintln!("ingest_ms={}", start.elapsed().as_millis())
    }
    let r = engine.finish(a.dedup, profile);
    if !a.quiet {
        if r.failed + r.unknown > 0 {
            eprintln!(
                "parse errors={} unresolved={} (use validate for details)",
                r.failed, r.unknown
            )
        }
        if r.truncated && limit > 0 {
            eprintln!(
                "PARTIAL: retained {} of {} selected records, before deduplication {} HTTP failures / {} requests across the selection",
                r.events.len(),
                r.selected,
                r.observed_failures,
                r.observed_requests
            )
        }
    }
    for (fmt, path) in formats.iter().zip(destinations) {
        let render_start = Instant::now();
        if fmt == "pdf" {
            let page = export::localized(&r, "html", &a.language)?;
            pdf::write(&page, &path)?;
            if !a.quiet {
                eprintln!("PDF report written")
            }
            continue;
        }
        let content=match fmt.as_str(){
     "inspect"|"validate"=>json!({"files":r.files,"total":r.total,"failed":r.failed,"unknown":r.unknown,"issues":r.issues}).to_string(),
     "summary"=>json!({"total":r.total,"failed":r.failed,"unknown":r.unknown,"selected":r.selected,"truncated":r.truncated,"retained":r.events.len(),"observed_requests":r.observed_requests,"observed_failures":r.observed_failures,"stats":r.stats}).to_string(),
     _=> export::localized(&r,fmt,&a.language)?
   };
        if a.review && !a.quiet {
            static REVIEW: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
                regex::Regex::new(r"(?i)(?:\b\d{12}\b|\b\d{1,3}(?:\.\d{1,3}){3}\b|[\w.+-]+@[\w.-]+\.|\bAKIA\w{16}|bearer\s+\S+)").unwrap()
            });
            eprintln!(
                "{fmt}: {} possible sensitive matches. Review manually before sharing.",
                REVIEW.find_iter(&content).count()
            )
        }
        save(&path, &content)?;
        if profile {
            eprintln!(
                "{fmt}_write_ms={} bytes={} total_ms={}",
                render_start.elapsed().as_millis(),
                content.len(),
                start.elapsed().as_millis()
            )
        }
        if !a.quiet && path != Path::new("-") {
            eprintln!("{fmt}: {} events written", r.events.len())
        }
    }
    Ok(
        if (mode == "validate" && (r.failed + r.unknown > 0 || r.total == 0)) || r.total == 0 {
            3
        } else {
            0
        },
    )
}
fn execute() -> Result<u8, String> {
    match Cli::parse().command{
 Command::Collect(a)=>collect_aws::run(a),
 Command::Inventory(a)=>inventory::run(a),
 Command::Sort(a)=>streaming::sort(a),
 Command::Tail(a)=>streaming::tail(a),
 Command::Analyze(a)=>run(a,"analyze"),
 Command::Inspect(a)=>run(a,"inspect"),
 Command::Validate(a)=>run(a,"validate"),
 Command::Timeline(a)=>run(a,"timeline"),
 Command::Summary(a)=>run(a,"summary"),
 Command::Init{path}=>save(&path,include_str!("../incidentrail.example.toml")).map(|_|0),
 Command::Sample{path,scenario,rows}=>sample::create(&path,&scenario,rows).map(|_|0).map_err(|_|"sample requires a new directory, a valid scenario 1..20 or all, and sufficient disk space".into())
 }
}
fn main() -> ExitCode {
    match execute() {
        Ok(c) => ExitCode::from(c),
        Err(e) => {
            eprintln!("incidentrail: {e}");
            ExitCode::FAILURE
        }
    }
}
