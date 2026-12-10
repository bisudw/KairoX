# KairoX

KairoX is an industrial-grade time-series historian written in Rust. It is a
drop-in replacement for [KairosDB](https://kairosdb.github.io/) 1.3: same REST
API, telnet protocol and query JSON. On top of that it adds a modern web UI,
security, clustering and features plant and process data needs.

- **Linux-first.** Production runs on Linux (Docker image, systemd unit).
  Windows and macOS are supported for development.
- **Cassandra 5.0.7+ first**, behind a storage layer so Postgres can follow.
- **REST and telnet ingest** in core. OPC UA, MQTT and other plant protocols
  come as separate connectors over a gRPC plugin interface.
- **Web UI** built with React, TypeScript, Vite and the Tabler (Bootstrap 5) theme.
- **Security** with local accounts, API keys and per-metric ACLs.
- **Scale-out** with gossip discovery, separate read and write clusters, and a
  local write-ahead log that keeps accepting data while Cassandra is down.

> Status: phase 0 (foundations). The server runs on an in-memory store with a
> local WAL. See [docs/roadmap.md](docs/roadmap.md).

## Quick start

```sh
# Server (in-memory store, data in ./data)
KAIROX_DATA_DIR=./data cargo run            # http://localhost:8080

# Write and query
curl -X POST localhost:8080/api/v1/datapoints \
  -d '[{"name":"cpu","tags":{"host":"a"},"datapoints":[[1700000000000,1.5]]}]'
curl -X POST localhost:8080/api/v1/datapoints/query \
  -d '{"start_absolute":0,"metrics":[{"name":"cpu","aggregators":[{"name":"avg"}]}]}'

# Web UI dev server (proxies /api to :8080)
cd frontend && npm install && npm run dev   # http://localhost:5173

# Everything in Docker, with Cassandra 5.0.7
docker compose -f deploy/docker-compose.yml up --build
```

On Windows PowerShell, use `$env:KAIROX_DATA_DIR="./data"; cargo run`.

## Repository layout

```
crates/
  kairox-core               data model: tags, values, quality, time units
  kairox-wal                write-ahead log (buffering while Cassandra is down)
  kairox-storage            storage traits, in-memory backend, conformance suite
  kairox-storage-cassandra  Cassandra 5 backend (phase 1)
  kairox-ingest             REST JSON and telnet parsers
  kairox-query              query engine: filters, group_by, aggregators
  kairox-auth               access modes, API keys, ACLs
  kairox-cluster            node roles, discovery, gossip, shards (phase 3)
  kairox-connector-sdk      SDK for OPC UA / MQTT / ... connectors (phase 2)
  kairox-api                HTTP API (axum)
  kairox-server             the `kairox` binary and its config
frontend/                   web UI (npm, React, Vite, Tabler)
tests/                      API integration tests, KairosDB golden tests
benches/                    ingest and query benchmarks (criterion)
deploy/                     Docker, docker-compose, systemd, default config
docs/                       plan, features, architecture, roadmap, releasing, ADRs
website/                    project website and docs (Astro Starlight, GitHub Pages)
scripts/github/             creates milestones, labels, issues, Projects board
.github/                    CI and release workflows, issue templates, backlog.json
```

## Documentation

The project website with user documentation, installation guides and the
roadmap is at **https://bisudw.github.io/KairoX/** (source in [website/](website/)).

- [Development plan](docs/plan.md)
- [Feature list](docs/features.md)
- [Architecture](docs/architecture.md)
- [Roadmap](docs/roadmap.md)
- [Development setup](docs/development.md)
- [Releasing](docs/releasing.md) and [CHANGELOG](CHANGELOG.md)
- [Architecture decision records](docs/adr/)

## License

Apache-2.0 (same as KairosDB). A LICENSE file still needs to be added.
