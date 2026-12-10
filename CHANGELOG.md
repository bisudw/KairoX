# Changelog

All notable changes to KairoX are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/). Release process: [docs/releasing.md](docs/releasing.md).

## [Unreleased]

### Added

- Cargo workspace with 11 `kairox-*` crates, seeded from the kairos-rs prototype.
- KairosDB-compatible REST API: `POST /api/v1/datapoints` (JSON, gzip),
  `POST /api/v1/datapoints/query`, `GET /api/v1/metricnames`, `version`, `health/check`.
- Query engine with tag filters, group by tag, and `sum`, `avg`, `min`, `max`, `count`.
- Async storage traits (`SeriesIndex`, `PointStore`, `MetaStore`), conformance
  suite, and an in-memory backend with a JSON write-ahead log.
- Telnet `put` / `putm` parser and ACL metric-pattern matcher.
- Web UI shell (React, TypeScript, Vite, Tabler) with a query explorer.
- Linux deployment: Docker image, docker-compose with Cassandra 5.0.7,
  hardened systemd unit, `/etc/kairox/kairox.toml` config.
- CI on Ubuntu (fmt, clippy, tests, cargo-deny, frontend, Docker build).
- Docs: feature list, architecture, roadmap, development plan, ADRs 0001 to 0009.

[Unreleased]: https://github.com/bisudw/KairoX/commits/main
