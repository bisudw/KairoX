# 0014. Users, groups, metric access rules and audit log (extends 0006)

- Status: Accepted
- Date: 2026-12-11

## Context

ADR 0006 set the access modes, the admin account and API keys, and named
local users and ACL rules without settling how they work. Plants need
several people with different rights (operators write their line, finance
reads energy), collectors that can only write their own metrics, and a
record of who changed what. The administrators are usually not security
specialists, so the model has to be small enough to explain on one screen.

## Decision

- **Users**: local accounts only (no LDAP or SSO). Name of 1 to 64 lowercase
  letters, digits, `.`, `_` or `-`; `admin` is reserved for the built-in
  account. Argon2id password of at least 12 characters. A user is either an
  administrator (may do everything the built-in admin can) or a plain user.
  Disabling a user or resetting the password ends their sessions at once.
- **Groups**: a name and a description. Users belong to any number of
  groups. Deleting a group removes its memberships and rules.
- **Rules are grants only**: subject (user or group) + metric pattern
  (exact, `prefix.*` or a glob with `*`) + read, write or read and write.
  No deny rules and no ordering, so the answer to "may Jane write
  `plant1.temp`?" is always the union of her rules and her groups' rules. A
  "test access" check in the API and UI explains each answer.
- **What the modes mean with rules**: passwordless ignores rules; mixed
  protects only the metrics some rule names, everything else stays open;
  authenticated allows only what rules grant. Administrators always pass.
- **API keys** may be limited to metric patterns (empty = every metric), on
  top of their read/write permission. Collectors get keys, not user accounts.
- **Checks** run once per request on the whole batch: a write is refused
  if any of its metrics is not allowed, a query if any metric it reads (or
  any `save_as` it writes) is not allowed. Metric name listings show only
  readable names. Exports by restricted principals may not use `*`
  patterns; imports need unrestricted write.
- **Audit log**: every change made through the API (non-GET admin and data
  deletion requests), every sign-in and failed sign-in, and refused requests
  (at most once a minute per actor, action, path and client address). Each
  event has time, actor (`admin`, `user:<name>`, `api_key:<id>`,
  `anonymous`), action, target, outcome (ok, denied, failed), detail and
  client address. Stored in `kairos_security.audit_log` partitioned by day
  with a TTL (`audit_retention_days`, default 365) on Cassandra, or in a
  rotated JSON-lines file under the data directory (`audit_file_mb`) on the
  memory backend. Events are also logged under the `audit` target, so they
  can be shipped to a SIEM with the normal log pipeline. Readable by
  administrators only (API, UI with filters and CSV download).

## Consequences

- Checks use the in-memory security cache, once per batch, so the hot path
  stays cheap.
- Grants-only rules cannot express "everything except X"; a prefix layout
  of metric names is needed for that, which plants usually have anyway.
- The audit log is append-only through the API; it is not tamper-proof
  against someone with Cassandra or file system access (signing events is
  left for e-signatures in phase 3).
- Tag conditions in rules stay in phase 3.
