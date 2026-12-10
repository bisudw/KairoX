# 0004. Plant protocols as separate connectors over gRPC

- Status: Accepted
- Date: 2026-12-10

## Context

An industrial historian needs OPC UA, MQTT / Sparkplug B, Modbus and more.
Building them into core would bloat it, tie releases together and widen the
attack surface.

## Decision

- Core ingest is REST and telnet only.
- Other protocols are connectors: separate processes with their own release
  cycle, talking to a node over a versioned gRPC API (`tonic`, `prost`).
- Connectors authenticate with API keys and are limited by the ACL.
- Each connector declares a JSON schema for its settings; the UI renders it.
- `kairox-connector-sdk` and a sample connector make third-party connectors
  possible. Connectors reuse `kairox-wal` for store-and-forward.

## Consequences

Core stays small. The gRPC contract must be versioned and kept stable.
