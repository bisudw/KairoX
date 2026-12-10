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

## Windows notes

- If `git` fails with "unable to get local issuer certificate", an antivirus
  or proxy is inspecting TLS. Use the Windows certificate store:
  `git config --global http.sslBackend schannel`.
- The repo uses LF line endings (`.gitattributes`), as Linux does.
