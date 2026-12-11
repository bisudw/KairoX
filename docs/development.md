# Development setup

KairoX targets Linux in production ([ADR 0008](adr/0008-linux-first.md)), but
the Rust code and the UI build on Linux, macOS and Windows.

## Tools

| Tool | Version | Linux / WSL2 | Windows |
|---|---|---|---|
| Rust | stable (via `rust-toolchain.toml`) | `curl https://sh.rustup.rs -sSf \| sh` | `winget install Rustlang.Rustup` |
| C toolchain | | `sudo apt install build-essential pkg-config` | Visual Studio 2022 Build Tools, "Desktop development with C++" |
| Node.js | 24 LTS (20.19+ works) | nodesource or `nvm` | `winget install OpenJS.NodeJS.LTS` |
| Docker | for Cassandra and golden tests | Docker Engine | Docker Desktop (WSL2 backend) |

WSL2 with Ubuntu is a good option on Windows: it matches production and CI.

## Everyday commands

```sh
cargo build                          # builds the kairox binary
cargo test --workspace               # unit, conformance and API tests
cargo clippy --workspace --all-targets
cargo fmt --all
cargo bench -p kairox-benches

KAIROX_DATA_DIR=./data cargo run     # server on :8080 with the memory backend

cd frontend
npm install
npm run dev                          # UI on :5173, proxies /api to :8080
npm run build                        # output in frontend/dist
```

Default paths are Linux ones (`/etc/kairox`, `/var/lib/kairox`). For local
runs, set `KAIROX_DATA_DIR` or pass `--config` with your own file.

## Cassandra locally

```sh
docker compose -f deploy/docker-compose.yml up cassandra
```

## A shared test server

`deploy/test-server/` runs Cassandra 5 and KairosDB 1.3 (with roll-ups on)
on one Linux machine with Docker, for a team or a laptop without Docker:

```sh
cd deploy/test-server
echo HOST_IP=<the server's address> > .env
docker compose up -d --build
```

Then point the tests at it with `KAIROX_TEST_CASSANDRA=<host>:9042` and
compare speed with `python3 tests/bench/compare_kairosdb.py`. Its KairosDB
stores in the same Cassandra; golden cases are recorded against a throwaway
H2 KairosDB with `tests/golden/record-in-docker.sh`.
Cassandra there has no authentication: keep the machine on a private network.

## Windows notes

- If `git` fails with "unable to get local issuer certificate", an antivirus
  or proxy is inspecting TLS. Use the Windows certificate store:
  `git config --global http.sslBackend schannel`.
- The repo uses LF line endings (`.gitattributes`), as Linux does.
