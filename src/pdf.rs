//! Render the generated offline report with an isolated Chromium profile.
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

struct Session(PathBuf);
impl Session {
    fn new() -> Result<Self, String> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "invalid clock")?
            .as_nanos();
        let dir = env::temp_dir().join(format!("incidentrail-pdf-{}-{nonce}", std::process::id()));
        let builder = fs::DirBuilder::new();
        #[cfg(unix)]
        let mut builder = builder;
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&dir)
            .map_err(|_| "cannot create private PDF directory")?;
        Ok(Self(dir))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("report.html"));
        let _ = fs::remove_file(self.0.join("report.pdf"));
        for _ in 0..5 {
            if fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        eprintln!("warning: temporary browser data could not be completely removed");
    }
}
fn candidates() -> Vec<PathBuf> {
    if let Some(bin) = env::var_os("INCIDENTRAIL_BROWSER") {
        return vec![bin.into()];
    }
    let mut bins = vec![];
    for key in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
        if let Some(base) = env::var_os(key) {
            for path in [
                "Microsoft/Edge/Application/msedge.exe",
                "Google/Chrome/Application/chrome.exe",
            ] {
                bins.push(Path::new(&base).join(path))
            }
        }
    }
    for path in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/microsoft-edge",
        "/snap/bin/chromium",
    ] {
        bins.push(path.into())
    }
    bins
}
pub fn write(html: &str, dest: &Path) -> Result<(), String> {
    let bin=candidates().into_iter().find(|p|p.is_absolute()&&p.is_file()).ok_or("PDF requires a local Chrome, Chromium or Edge executable. Set INCIDENTRAIL_BROWSER to its absolute path, or use the HTML print button")?;
    let session = Session::new()?;
    let input = session.0.join("report.html");
    let pdf = session.0.join("report.pdf");
    fs::write(&input, html).map_err(|_| "cannot stage PDF input")?;
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .args([
            "--headless=new",
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-sync",
            "--disable-background-networking",
            "--disable-component-update",
            "--no-pdf-header-footer",
            "--disable-gpu",
            "--host-resolver-rules=MAP * ~NOTFOUND",
        ])
        .arg(format!(
            "--user-data-dir={}",
            session.0.join("profile").display()
        ))
        .arg(format!("--print-to-pdf={}", pdf.display()))
        .arg(input)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "failed to start local browser")?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("browser PDF export failed".into()),
            Ok(None) if start.elapsed() < Duration::from_secs(90) => {
                std::thread::sleep(Duration::from_millis(100))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("PDF rendering interrupted or timed out".into());
            }
        }
    }
    let data = fs::read(pdf).map_err(|_| "browser did not generate PDF")?;
    if !data.starts_with(b"%PDF-") || data.len() < 1024 || !data.windows(5).any(|w| w == b"%%EOF") {
        return Err("invalid or incomplete PDF".into());
    }
    fs::File::create_new(dest)
        .and_then(|mut f| f.write_all(&data))
        .map_err(|_| "cannot create new PDF output".into())
}
