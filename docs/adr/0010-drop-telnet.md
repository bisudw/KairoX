# 0010. Drop the telnet protocol

- Status: Accepted
- Date: 2026-12-10

## Context

KairosDB 1.3 accepts `put` / `putm` lines on a telnet port (4242), plus
`version` and `exit`. KairoX phase 1 implemented the listener with TLS, an
`auth <key>` line and backpressure. None of KairoX's users send data over
telnet; they use the REST API or will use connectors.

## Decision

KairoX has no telnet listener and no telnet commands. REST
(`POST /api/v1/datapoints`) is the only core ingest path; plant protocols
arrive through connectors (ADR 0004). Port 4242 is not opened. A
`[telnet]` section in the configuration is rejected at start-up so an old
config does not silently stop working.

## Consequences

- One ingest path to secure, test and document; a smaller attack surface
  (no long-lived unauthenticated TCP sessions, no second TLS listener).
- KairoX is a drop-in replacement for KairosDB 1.3's REST API and query
  JSON, not for its telnet protocol. A collector that only speaks telnet
  (for example an old tcollector setup) needs a REST output or a small
  relay. If a real user needs it, telnet can come back as a connector.
