---
title: Access control (ACL)
description: Per-metric access control rules, planned for phase 2.
---

:::note[Planned for phase 2]
Users, groups and per-metric ACLs are designed and the metric pattern matcher
is built, but enforcement ships in phase 2. Today, API keys carry a single
`read`, `write` or `read_write` permission for all metrics.
:::

## Rules

An ACL rule has three parts:

| Part | Values |
|---|---|
| Principal | A user, a group or an API key |
| Metric pattern | Exact (`plant1.boiler.temp`), prefix (`plant1.`) or glob (`plant*.boiler.*`) |
| Permission | `read`, `write` or `read_write` |

In `authenticated` mode access is **denied by default**: a principal can use
only metrics a rule grants. In `mixed` mode, metrics that no rule protects
stay open, so legacy clients keep working while sensitive metrics are locked
down.

## How checks run

- A write is checked once per distinct metric in the batch. If any metric is
  denied, the whole batch is rejected.
- Queries are checked per metric in the request.
- Rules are cached on every node, so checks stay off the hot path.

## Later

Phase 4 adds tag conditions to rules (for example, `site=north` only) and
client-certificate login. Connectors authenticate with API keys and are
limited by the same ACL.
