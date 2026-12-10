---
title: Linux packages
description: Install KairoX on Linux from a GitHub Release tarball.
---

Every KairoX release publishes tarballs for `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu` on [GitHub Releases](https://github.com/bisudw/KairoX/releases),
each with a `.sha256` checksum file.

A tarball contains:

```
kairox-<version>-<target>/
  kairox            the server binary
  ui/               built web UI
  kairox.toml       default configuration
  kairox.service    systemd unit
  README.md
  CHANGELOG.md
```

## Install

```sh
VERSION=0.1.0                      # pick a release
TARGET=x86_64-unknown-linux-gnu    # or aarch64-unknown-linux-gnu
BASE=https://github.com/bisudw/KairoX/releases/download/v$VERSION

curl -LO $BASE/kairox-$VERSION-$TARGET.tar.gz
curl -LO $BASE/kairox-$VERSION-$TARGET.tar.gz.sha256
sha256sum -c kairox-$VERSION-$TARGET.tar.gz.sha256

tar -xzf kairox-$VERSION-$TARGET.tar.gz
cd kairox-$VERSION-$TARGET

# user, binary, UI and config
sudo useradd --system --home-dir /var/lib/kairox --shell /usr/sbin/nologin kairox
sudo install -m 755 kairox /usr/bin/kairox
sudo mkdir -p /usr/share/kairox && sudo cp -r ui /usr/share/kairox/ui
sudo install -D -m 640 -o root -g kairox kairox.toml /etc/kairox/kairox.toml
```

Then edit `/etc/kairox/kairox.toml` (at least the `[storage]` section; see
[Configuration](../../reference/configuration/)) and run it as a
[systemd service](../../install/systemd/).

## Check it

```sh
curl -s localhost:8080/api/v1/version
# {"version":"KairoX 0.1.0"}
curl -si localhost:8080/api/v1/health/check | head -1
# HTTP/1.1 204 No Content
```

## Upgrade

1. Download and verify the new tarball.
2. Replace `/usr/bin/kairox` and `/usr/share/kairox/ui`.
3. `sudo systemctl restart kairox`. On stop, KairoX flushes its WAL (up to
   60 seconds with the shipped unit); anything left is replayed on start.

Read the [CHANGELOG](https://github.com/bisudw/KairoX/blob/main/CHANGELOG.md)
before upgrading: until 1.0, minor versions may break compatibility.
