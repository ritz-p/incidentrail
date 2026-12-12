# Dependency decisions

Rust 1.98.1 stable is pinned for reproducibility. Cargo.lock records exact resolutions. Cargo.toml declares an edition-2024 minimum of 1.85, which is not a verified compatibility claim for every dependency. Use the pinned version for local checks.

|Crates|Why they are here|Trade-off|
|---|---|---|
|chrono, chrono-tz|UTC nanoseconds, offsets, IANA transitions|Embedded zone data increases size and needs releases for rule changes. The wall clock is not used for analysis.|
|serde, serde_json, toml|Typed configuration, record envelopes, report serialization|JSON documents are bounded. Use JSONL for large extracts.|
|csv|Quoted records, delimiters and portable CSV output|Additional framing and record limits are necessary for malformed inputs.|
|flate2|Reader-based gzip decompression|Pure Rust default backend. Expanded bytes still require CPU.|
|regex|Classification, detection and redaction without runtime code loading|Build patterns once. Text matches do not understand every encoding.|
|clap|Consistent command parsing and help|CLI only in application code. Consider making this dependency optional for browser packaging.|
|tempfile, proptest|Isolated CLI tests and generated properties|Development dependencies only.|

No AWS SDK, HTTP client, database or third-party JavaScript at runtime. See deny.toml for the dependency license allow-list. The initial license field review is not a full legal or maintenance audit. Recheck transitive dependencies, supported Rust releases and upstream activity when updating. Update the lockfile intentionally and rerun the synthetic corpus, browser check and benchmarks.
