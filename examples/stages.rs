//! Independent timings on synthetic data. Run in release mode.
use flate2::{Compression, read::MultiGzDecoder, write::GzEncoder};
use incidentrail::{
    InputOptions,
    analysis::{self, AnalysisConfig},
    engine::sort,
    input,
};
use std::{
    io::{self, Write},
    time::Instant,
};
fn measure<T>(stage: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let result = f();
    println!("{stage} {:.3} ms", t.elapsed().as_secs_f64() * 1000.);
    result
}
fn main() {
    let mut file = tempfile::tempfile().unwrap();
    for i in (0..25000).rev() {
        writeln!(
            file,
            "{} service=API request_id=req-{} status={}",
            1797091200000u64 + i,
            i / 2,
            if i % 10 == 0 { 500 } else { 200 }
        )
        .unwrap();
    }
    use std::io::{Read, Seek};
    file.rewind().unwrap();
    let bytes = measure("cached_read", || {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        bytes
    });
    let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
    zip.write_all(&bytes).unwrap();
    let compressed = zip.finish().unwrap();
    let size = measure("gzip_to_sink", || {
        io::copy(&mut MultiGzDecoder::new(&compressed[..]), &mut io::sink()).unwrap()
    });
    assert_eq!(bytes.len() as u64, size);
    let mut events = measure("parse_with_normalization", || {
        let mut list = Vec::new();
        input::read(&bytes[..], "events.log", &InputOptions::default(), |e| {
            list.push(e.unwrap())
        });
        list
    });
    assert_eq!(events.len(), 25000);
    measure("timestamp_replay", || {
        for e in &events {
            std::hint::black_box(input::timestamp(&e.original, "", 0).unwrap());
        }
    });
    measure("classify", || {
        for (i, e) in events.iter_mut().enumerate() {
            e.id = i as u64 + 1;
            analysis::classify(e)
        }
    });
    measure("sort", || sort(&mut events));
    let cfg = AnalysisConfig::default();
    let links = measure("links_only", || analysis::links(&events, &cfg));
    let stats = measure("stats_including_links", || analysis::analyze(&events, &cfg));
    assert!(!links.0.is_empty());
    assert_eq!(stats["failed"], 2500);
}
