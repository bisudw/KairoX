# 0006. Security model: access modes, accounts, API keys, ACL

- Status: Accepted
- Date: 2026-12-10

## Context

KairosDB has no authentication. Industrial sites (IEC 62443, FDA Part 11,
NERC CIP) need identification, access control and audit trails.

## Decision

- Three access modes: passwordless (KairosDB behaviour), mixed (protected
  metrics need ACL), authenticated (everything needs a principal).
- The admin account always needs a password, set at first start from a
  one-time setup token printed in the log. Argon2id hashes.
- Local users (HTTP Basic, exchanged for an HttpOnly session cookie in the UI).
- API keys: 32 random bytes shown once, stored as SHA-256; `Authorization:
  Bearer` on REST, an `auth <key>` first line on telnet.
- ACL rule = principal + metric pattern (exact, prefix, glob) + permission
  (read, write, read_write). Deny by default in authenticated mode.
- All security data in the Cassandra keyspace `kairos_security`, replicated
  to both datacenters, cached in memory on every node. TLS private keys are
  encrypted with AES-256-GCM under a master key that never lives in Cassandra.
- LDAP / OIDC are out of scope for now.

## Consequences

Auth must be cheap on the hot path (cached, per-metric checks once per
batch); a benchmark compares auth on and off.
