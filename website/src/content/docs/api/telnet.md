---
title: Telnet protocol
description: Line-based ingest on port 4242, compatible with KairosDB.
---

The telnet listener accepts KairosDB's line protocol on port 4242
(`[telnet] listen`). It is the fastest way to stream points from collectors
and gateways.

## Commands

```text
put  <metric> <timestamp> <value> <tag>=<value> [<tag>=<value> ...]
putm <metric> <timestamp_ms> <value> <tag>=<value> [...]
version
exit
auth <api key>
```

- `put` takes seconds or milliseconds. As in KairosDB 1.3.0, a timestamp
  below 3,000,000,000 is read as seconds and multiplied by 1,000.
- `putm` always takes milliseconds.
- At least one tag is required. Values must be finite numbers.
- `version` answers with the server version; `exit` closes the connection.

```sh
printf 'put boiler.temp 1700000000 482.6 site=north unit=b1\n' | nc localhost 4242
printf 'putm boiler.temp 1700000000500 482.7 site=north unit=b1\n' | nc localhost 4242
```

## Batching and errors

Lines are batched: a batch is written when the connection has no more
buffered input, or when it holds 10,000 points. As in KairosDB, a bad line is
logged and skipped without a reply. Lines are limited to 64 KiB.

## Backpressure

When the write-ahead log is full, the connection stops reading and retries
every second. TCP flow control then slows the sender, so points are delayed
rather than dropped.

## Authentication

Send `auth <key>` with an API key that has write permission.

- In `authenticated` mode it must be the first line, or the connection is
  closed.
- In any mode, a wrong key closes the connection.
- Revoking a key also ends telnet connections that logged in with it.

```text
auth kx_3f9c...
put boiler.temp 1700000000 482.6 site=north
```

## TLS

With `[telnet.tls]` configured, the port accepts only TLS connections:

```sh
openssl s_client -quiet -connect historian.example.com:4242 <<'EOF2'
auth kx_3f9c...
put boiler.temp 1700000000 482.6 site=north
EOF2
```

See [TLS](../../security/tls/).
