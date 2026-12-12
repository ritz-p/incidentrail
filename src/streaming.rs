//! Streaming CLI paths. Runs contain masked events only. No user path is overwritten.
use super::{Config, Engine, Select, collect};
use clap::Args;
use incidentrail::Event;
use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    fs::{self, File},
    io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration,
};
const IO: &str = "stream read or write failed (check permissions and available space)";
const FAN_IN: usize = 16;
struct Scratch(PathBuf);
impl Scratch {
    fn new(base: &Path) -> Result<Self, String> {
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let mut builder = builder;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| IO)?
            .as_nanos();
        let path = base.join(format!(".incidentrail-{}-{nonce}", std::process::id()));
        builder.create(&path).map_err(|_| IO)?;
        Ok(Self(path))
    }
    fn path(&self) -> &Path {
        &self.0
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if let Ok(files) = self.0.read_dir() {
            for file in files.flatten() {
                if file.file_type().is_ok_and(|ty| ty.is_file()) {
                    let _ = fs::remove_file(file.path());
                }
            }
        }
        let _ = fs::remove_dir(&self.0);
    }
}
#[derive(Args)]
pub struct Sort {
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    #[arg(short, long)]
    output: PathBuf,
    #[arg(long)]
    config: Option<PathBuf>,
    /// Flush after this many records or approximately 16 MiB, whichever comes first
    #[arg(long, default_value_t = 10000)]
    chunk_events: usize,
    #[arg(long)]
    temp_dir: Option<PathBuf>,
}
#[derive(Args)]
pub struct Tail {
    file: PathBuf,
    #[arg(long)]
    config: Option<PathBuf>,
    /// Include existing lines
    #[arg(long)]
    from_start: bool,
    /// Exit after N emitted records (zero follows continuously)
    #[arg(long, default_value_t = 0)]
    limit: u64,
    #[arg(long, default_value_t = 250)]
    poll_ms: u64,
}
fn engine(config: Option<PathBuf>) -> Result<Engine, String> {
    let cfg: Config = if let Some(p) = config {
        toml::from_str(&fs::read_to_string(p).map_err(|_| IO)?)
            .map_err(|_| "invalid stream configuration")?
    } else {
        Config::default()
    };
    Engine::new(cfg, Select::default(), 0, false)
}
fn put(out: &mut impl Write, e: &Event) -> Result<(), String> {
    serde_json::to_writer(&mut *out, e).map_err(|_| IO)?;
    out.write_all(b"\n").map_err(|_| IO.into())
}
fn merge(paths: &[PathBuf], out: &mut impl Write) -> Result<(), String> {
    let mut readers = paths
        .iter()
        .map(|p| File::open(p).map(|f| BufReader::new(f).lines()))
        .collect::<io::Result<Vec<_>>>()
        .map_err(|_| IO)?;
    let mut heap = BinaryHeap::new();
    let mut slots = vec![None; paths.len()];
    let mut advance = |i: usize,
                       heap: &mut BinaryHeap<_>,
                       slots: &mut Vec<Option<Event>>|
     -> Result<(), String> {
        if let Some(line) = readers[i].next() {
            let e: Event =
                serde_json::from_str(&line.map_err(|_| IO)?).map_err(|_| "invalid sort run")?;
            heap.push(Reverse((e.utc.is_none(), e.utc, e.id, i)));
            slots[i] = Some(e);
        }
        Ok(())
    };
    for i in 0..paths.len() {
        advance(i, &mut heap, &mut slots)?
    }
    while let Some(Reverse((_, _, _, i))) = heap.pop() {
        put(out, &slots[i].take().ok_or(IO)?)?;
        advance(i, &mut heap, &mut slots)?;
    }
    Ok(())
}
fn flush_run(dir: &Path, paths: &mut Vec<PathBuf>, chunk: &mut Vec<Event>) -> Result<(), String> {
    if chunk.is_empty() {
        return Ok(());
    }
    incidentrail::engine::sort(chunk);
    let path = dir.join(format!("0-{}", paths.len()));
    let mut file = BufWriter::new(File::create_new(&path).map_err(|_| IO)?);
    for e in chunk.drain(..) {
        put(&mut file, &e)?
    }
    file.flush().map_err(|_| IO)?;
    paths.push(path);
    Ok(())
}
pub fn sort(a: Sort) -> Result<u8, String> {
    if a.chunk_events == 0 || a.output.exists() || a.output == Path::new("-") {
        return Err("choose a positive chunk size and a new output file".into());
    }
    let mut inputs = vec![];
    for p in a.inputs {
        collect(&p, &mut inputs).map_err(|_| "invalid sort input")?
    }
    inputs.sort();
    inputs.dedup();
    if inputs.is_empty() {
        return Err("no input files".into());
    }
    let tmp = Scratch::new(&a.temp_dir.unwrap_or_else(std::env::temp_dir))?;
    let mut engine = engine(a.config)?;
    let mut runs = vec![];
    let mut chunk = vec![];
    let mut bytes = 0;
    for path in inputs {
        let input: Box<dyn Read> = if path == Path::new("-") {
            Box::new(io::stdin().lock())
        } else {
            Box::new(File::open(&path).map_err(|_| IO)?)
        };
        engine.stream(input, &path.to_string_lossy(), "", |e| {
            bytes += e.raw.len() * 3 + 1024;
            chunk.push(e);
            if chunk.len() >= a.chunk_events || bytes >= 16 * 1024 * 1024 {
                flush_run(tmp.path(), &mut runs, &mut chunk)?;
                bytes = 0;
            }
            Ok(())
        })?;
    }
    flush_run(tmp.path(), &mut runs, &mut chunk)?;
    let mut pass = 0;
    while runs.len() > FAN_IN {
        pass += 1;
        let mut next = vec![];
        for group in runs.chunks(FAN_IN) {
            let p = tmp.path().join(format!("{pass}-{}", next.len()));
            let mut out = BufWriter::new(File::create_new(&p).map_err(|_| IO)?);
            merge(group, &mut out)?;
            out.flush().map_err(|_| IO)?;
            for old in group {
                fs::remove_file(old).map_err(|_| IO)?
            }
            next.push(p)
        }
        runs = next;
    }
    let dir = a
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let final_dir = Scratch::new(dir)?;
    let staged = final_dir.path().join("output");
    {
        let mut out = BufWriter::new(File::create_new(&staged).map_err(|_| IO)?);
        merge(&runs, &mut out)?;
        out.flush().map_err(|_| IO)?;
    }
    if fs::hard_link(&staged, &a.output).is_err() {
        let mut out = File::create_new(a.output).map_err(|_| "cannot create new sorted output")?;
        io::copy(&mut File::open(staged).map_err(|_| IO)?, &mut out).map_err(|_| IO)?;
    }
    let r = engine.report;
    eprintln!(
        "sorted={} parse_errors={} unresolved={}",
        r.selected, r.failed, r.unknown
    );
    Ok(if r.selected == 0 || r.failed > 0 {
        3
    } else {
        0
    })
}

pub fn tail(a: Tail) -> Result<u8, String> {
    if !a.file.is_file()
        || a.file.extension().is_some_and(|s| s == "gz")
        || !(10..=60000).contains(&a.poll_ms)
    {
        return Err("expected a plain local log and --poll-ms in 10..60000".into());
    }
    let mut file = File::open(&a.file).map_err(|_| IO)?;
    let mut engine = engine(a.config)?;
    let mut offset = if a.from_start {
        0
    } else {
        file.seek(SeekFrom::End(0)).map_err(|_| IO)?
    };
    let mut buf = [0u8; 65536];
    let mut partial = vec![];
    let mut discard = false;
    let mut line = 0;
    let mut count = 0;
    let mut out = io::stdout().lock();
    loop {
        let n = file.read(&mut buf).map_err(|_| IO)?;
        if n == 0 {
            std::thread::sleep(Duration::from_millis(a.poll_ms));
            if file.metadata().map_err(|_| IO)?.len() < offset {
                file.rewind().map_err(|_| IO)?;
                offset = 0;
                partial.clear();
                discard = false;
                line = 0;
            }
            continue;
        }
        offset += n as u64;
        for &b in &buf[..n] {
            if b != b'\n' {
                if partial.len() >= 1024 * 1024 {
                    discard = true
                }
                if !discard {
                    partial.push(b)
                }
                continue;
            }
            line += 1;
            if discard {
                eprintln!("skipped oversized line {line}");
                discard = false
            } else if !partial.iter().all(u8::is_ascii_whitespace) {
                let failed = engine.report.failed;
                engine.stream(&partial[..], &a.file.to_string_lossy(), "", |mut e| {
                    e.line = line;
                    if a.limit == 0 || count < a.limit {
                        put(&mut out, &e)?;
                        out.flush().map_err(|_| IO)?;
                        count += 1
                    }
                    Ok(())
                })?;
                if engine.report.failed != failed {
                    eprintln!("invalid record at line {line}")
                }
                engine.report.files.clear();
                if a.limit > 0 && count >= a.limit {
                    return Ok(0);
                }
            }
            partial.clear();
        }
    }
}
