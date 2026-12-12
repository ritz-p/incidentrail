FROM rust:1.98.1-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock incidentrail.example.toml ./
COPY src ./src
RUN cargo build --locked --release && ./target/release/incidentrail --version

FROM debian:bookworm-slim
COPY --from=build /build/target/release/incidentrail /usr/local/bin/incidentrail
COPY LICENSE /usr/share/doc/incidentrail/LICENSE
WORKDIR /data
USER 65532:65532
ENTRYPOINT ["incidentrail"]
CMD ["--help"]
