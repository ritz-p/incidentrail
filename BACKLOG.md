# Roadmap and known limits

## 0.1.0 · local build

- Local Rust library and CLI, S-priority AWS inputs, manual JSON/CSV and gzip, UTC normalization, correction, deterministic ordering, filtering, counts, masked offline exports, demos and CI definitions are present.
- Additional functionality already available includes a subset of the 0.2 inputs, ID and rule correlations, threshold and moving-window flags, time/request/latency SLOs, click-through graphs and annotation files. Treat the findings as observational.
- Before a packaged release, verify clean builds on Linux and macOS, check browser behavior outside Edge, review MIT and dependency notices, and run coverage, mutations and cargo-deny. No package has been published.

## 0.2 · investigation and scale

- Extend the external sort command with a multi-resolution time index for interactive reports. Current limits keep a prefix of input records. A large first file can consume the detail allowance before other files. Detailed statistics then cover only that prefix. Preserve masked aggregate data for every time bin and cap per-key memory.
- Measure parallel per-file parsing vs a single worker. Intern recurring strings, preserve deterministic global IDs, page events on demand and separate browser summaries from shard files. Add compressed-bomb and high-cardinality stress tests.
- Expand dedicated adapters for CodeDeploy, GitHub Actions, Datadog, Kubernetes and additional Lambda exports. See docs/changes.md and docs/platform.md for the currently supported subsets. Add YAML and configurable Markdown templates. Annotations are sidecars, not edits to source evidence.
- Add more explicit drift models, scoped SLO selectors, evaluation of incident grouping and tuned false-positive tests. Twenty demo stories share a synthetic checkout workload and some common log patterns. Real provider behavior and deployment rollback causality are not verified.
- Extend configurable key and pattern masking to encoded payloads. Add an interactive review queue. The current redaction and review rules can miss sensitive text or replace legitimate text.

## 0.3 · browser and topology

- Extend the [local planorama overlay](docs/planorama.md) with versioned exchange fixtures, time-bounded node bindings and a second aggregate consumer. Keep static references distinct from runtime evidence.
- Exercise the in-memory core in a browser Web Worker, with JS bindings, bounded chunk ingestion and an explicit runtime memory budget. No file-in-browser analysis UI is shipped.

## 0.4 and later

Investigate Google Cloud, Azure, Alertmanager, Grafana, Slack, a public parser API, seasonal change-point models, comparison of independent incidents and multi-incident measures.
