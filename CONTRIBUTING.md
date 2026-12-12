# Contributing

Start with [the architecture](docs/architecture.md), [collection formats](docs/formats.md) and [analysis definitions](docs/analysis.md). Use only synthetic evidence. Never include credentials, real account names or customer records in tests or bug reports.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked
cargo test --locked
cargo test --locked --doc
cargo test --release --locked --test pipeline scale -- --ignored --nocapture
cargo run --release --locked --example stages
```

Use the pinned toolchain. See [Windows setup](docs/cli.md) if link.exe is missing. After fetching dependencies, run verification with --offline. Add a parser by extending src/input.rs detection and the appropriate input module. Emit an Issue with a location and recovery hint for every rejected record. Test auto and forced formats, unknown fields, time correction, mixed files and privacy. Add analytical functions under src/analysis and call them from analyze. Use ordered output and include supporting IDs. Add renderers to src/export.rs and the CLI allowlist. Do not give renderers access to input paths or unmasked originals.

Windows integration checks are in scripts/scenarios.ps1 and scripts/browser.ps1. Run the browser script only on generated test data. The CI matrix targets Linux, Windows and macOS. License review uses cargo-deny. Scheduled or manual verification separates coverage, mutations and scale from normal changes. No workflow publishes artifacts to a package registry.
