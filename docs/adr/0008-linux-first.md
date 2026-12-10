# 0008. Linux-first

- Status: Accepted
- Date: 2026-12-10

## Context

Production historians run on Linux servers, VMs and Kubernetes. Development
may happen on Windows machines.

## Decision

- Linux is the production platform. CI runs on Ubuntu.
- Ship a Docker image (Debian slim, non-root user, tini) and a hardened
  systemd unit.
- Default paths: `/etc/kairox/kairox.toml`, `/var/lib/kairox`,
  `/usr/share/kairox/ui`, `/usr/bin/kairox`.
- Handle SIGTERM for graceful shutdown (systemd, Docker, Kubernetes).
- No Windows-only dependencies. Windows and macOS remain supported for
  development builds; WSL2 is recommended on Windows.
- LF line endings in the repo.

## Consequences

Linux-specific features (io_uring, `fallocate`, etc.) may be used later
behind `cfg(target_os = "linux")` with portable fallbacks for dev builds.
