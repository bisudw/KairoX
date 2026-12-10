# 0003. Drop Graphite ingest

- Status: Accepted
- Date: 2026-12-10

## Context

In KairosDB, Graphite support lived in the separate kairos-carbon plugin.
Graphite's dotted names carry no real tags, so every install needed a tag parser.

## Decision

KairoX does not ingest Graphite. Clients use the REST API, telnet `put` or a
connector. It may return as a connector if a real user needs it.

## Consequences

Smaller core and attack surface. Users migrating from Graphite collectors
must switch protocol.
