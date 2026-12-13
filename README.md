# incidentrail

Reconstruct an incident from local files and open the evidence in one HTML file. incidentrail merges AWS exports, application logs and operator notes in UTC. It keeps unresolved timestamps visible, links estimates to events and leaves root cause open for review.

[日本語](README.ja.md) · [Formats and collection](docs/formats.md) · [Analysis rules](docs/analysis.md) · [CLI](docs/cli.md) · [Limits](BACKLOG.md)

![A locally generated report with service lanes and HTTP counts](docs/dashboard.png)

## Quick start on Windows

Install Rust and a linker as described [below](#build-from-source). In PowerShell, run these commands from the repository root. The sample is fictional. Choose new output names when rerunning the commands.

```powershell
cargo build --release --locked
.\target\release\incidentrail.exe sample
.\target\release\incidentrail.exe inspect sample/logs
.\target\release\incidentrail.exe validate sample/logs
.\target\release\incidentrail.exe analyze sample/logs --config sample/report.toml --format html,markdown,json,csv,svg --output report --review
.\target\release\incidentrail.exe timeline sample/logs --timezone Asia/Tokyo --errors --service ALB
```

Open `report.html` directly in a browser. Zoom in on the ALB lane with the mouse wheel, filter for errors and select a row to inspect the evidence. The language menu switches the UI to English. The sample includes 325 HTTP observations and 79 failures. The estimated incident interval comes from event markers. The budget estimate assumes 250,000 requests over the selected SLO period. `expected.json` is an answer key outside the input directory.

## Investigate a specific resource

In the sample, search for `env:production service:checkout version:v2`. Switch to resource lanes, open a task and compare it with the other task. All 79 failed requests were routed to one mapped task, while the other handled 246 successful requests. The sample includes a fictional [inventory with validity intervals](docs/resources.md). An association alone cannot establish the cause.

Use the [dashboard](docs/dashboard.md) to inspect each event. Follow a [trace](docs/traces.md) across the ALB and application, compare [deployment windows](docs/versions.md) or open the local [planorama example](examples/planorama-sample.svg) in the topology tab. Imported diagram names are visible in that tab.


## Follow an order across two services

```sh
incidentrail inventory examples/multiservice/inventory.toml -o private.toml
incidentrail analyze examples/multiservice/events --config private.toml --format html,postmortem -o orders
incidentrail analyze examples/telemetry -o signals.html
```

Open `orders.html` and use Investigation to compare failure windows, error templates and service dependencies. Follow references in `orders.postmortem.md` back to individual observations. The [exercise](examples/multiservice/README.md) includes six requests observed at four locations. Keep [inventory](docs/inventory.md) output private.

- [Metrics and OpenTelemetry](docs/telemetry.md) · [Cause investigation](docs/investigation.md) · [Postmortem](docs/postmortem.md)
- [Saved searches, log context, config diffs and sessions](docs/workspace.md)
- [Live tail and external sorting](docs/streaming.md) · [Custom parsers and redaction](docs/controls.md) · [Docker and native packages](docs/distribution.md)

## Investigate a failing deployment

In the order example, open **Diagnosis** to compare the payments canary (2 failures in 2 observations) with the stable version (0 in 4). Check the sample size and follow the evidence before attributing the failures to a task. Use **Flows** to inspect each request and compare latency distributions on the dashboard.

- [Resource attribution and evidence quality](docs/diagnosis.md) · [Account and region boundaries](docs/scopes.md)
- [Service map, waterfall and replay](docs/flows.md) · [Custom dashboards](docs/boards.md)
- [Platform events](docs/platform.md) · [Changes from Terraform and GitHub Actions](docs/changes.md) · [Optional AWS collection](docs/collect.md)

```sh
incidentrail analyze examples/multiservice/events --config private.toml --language en --format html,pdf -o orders-en
```

[PDF export](docs/reports.md) requires a local Chrome, Chromium or Edge installation. Japanese is the default. You can switch languages in the HTML report.
## Build from source

Install rustup and a native linker. On Windows use Visual Studio Build Tools with Desktop development with C++ and a Windows SDK, or the [GNU alternative](docs/cli.md). Linux needs a C linker such as GCC, macOS needs the Xcode command line tools. The toolchain file pins Rust 1.98.1. The initial toolchain and dependency download requires network access. Once cached, add `--offline` to Cargo. Normal analysis and viewing do not need a network connection, credentials, hosted services, a database or a model.

```sh
git clone https://github.com/ritz-p/incidentrail.git
cd incidentrail
cargo build --release --locked
cargo run --release --locked -- sample example-data
cargo run --release --locked -- analyze example-data/logs --config example-data/report.toml --output example.html
```

## Scope

- Read ALB, CloudTrail, CloudWatch Logs, ECS, CSV, JSON/JSONL, timestamped text and manual events, including gzip. See [formats](docs/formats.md) for additional subsets. No automatic cloud collection.
- Write HTML, Markdown and PDF in Japanese or English, or export JSON, CSV and SVG. Review inferred incident times, changes, correlation evidence, anomaly flags and SLO assumptions. Multiple simultaneous incidents can share one estimate.
- Masking defaults on. Inspect each output before sharing. Text, identifiers, notes and uncommon secrets may remain. `--no-mask` is for private review only.
- Default detail retention is the first 25,000 selected events in input order, subject to an additional size limit. The scan continues for overall counts. Time series, percentiles, correlations and SLOs describe retained records. Narrow the input or time window when the report is partial.
- This 0.1.0 development build includes selected 0.2 features. Browser log ingestion and complete multi-cloud coverage are future work. No public release has been made.

See [development](CONTRIBUTING.md), [design](docs/architecture.md), [benchmarks](docs/performance.md), [comparison](docs/comparison.md), [planorama integration](docs/planorama.md) and [progress](PROGRESS.md). [MIT license](LICENSE).
