# Packages and Docker

For development builds, run `cargo build --release --locked` and `./scripts/package.ps1` in PowerShell. The output includes a binary, MIT notice, documentation, fictional examples and a SHA-256 file. Extract before running. Windows builds use ZIP. Linux and macOS builds use tar.gz. The Rust host triple in the filename identifies the architecture. On Unix, run `sha256sum -c <file>.sha256` or `shasum -a 256 -c <file>.sha256` in the download directory. On Windows compare `Get-FileHash <file>` to the checksum.

The Packages workflow tests native binaries on Windows, Linux and macOS and builds a Linux Docker image. A packaging PR or a manual run uploads CI artifacts only. A pushed version tag matching Cargo.toml (such as `v0.1.0`) triggers the same checks and creates a **draft** GitHub release after verifying checksums. Maintainers review the changelog, licenses and assets before publishing. Existing releases are never replaced. No registry upload is configured.

```sh
docker build -t incidentrail:local .
docker run --rm --read-only --network none -v "$PWD/examples/telemetry:/input:ro" incidentrail:local validate /input
docker run --rm --read-only --network none -v "$PWD/examples/telemetry:/input:ro" incidentrail:local analyze /input --format html -o - > metrics.html
```

Use the second example with a new destination in a POSIX shell. Alternatively use `docker load -i incidentrail-docker-linux-amd64.tar.gz` for the saved image. Building requires dependency downloads. Execution uses UID/GID 65532. Only mount required input files, preferably read-only. Provide a separate writable directory for output and writable temporary storage for `sort`. Never include real logs in the build context.
