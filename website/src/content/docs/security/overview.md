---
title: Security model
description: Access modes, the admin account, credentials and where security data lives.
---

KairosDB has no authentication. Industrial sites working to IEC 62443,
FDA 21 CFR Part 11 or NERC CIP need identification, access control and audit
trails. KairoX adds them without breaking KairosDB clients by default.

## Access modes

Set with `[security] access_mode` or `KAIROX_ACCESS_MODE`.

| Mode | Data reads and writes | Use when |
|---|---|---|
| `passwordless` (default) | Open to anyone who can reach the port, like KairosDB | Migrating existing clients; trusted networks |
| `mixed` | Open, except metrics named by an [access rule](../../security/acl/) | Protecting sensitive metrics while legacy clients keep working |
| `authenticated` | Every request needs a user, an API key or a UI session; [rules](../../security/acl/) say which metrics | Production on shared or untrusted networks |

Version and health endpoints are open in every mode so load balancers can
probe them.

## The admin account

The admin account **always** needs a password, in every mode. It protects
the security pages, API key management and password changes.

- On first start, with no password stored, the node logs a one-time setup
  token (`setup_token=...`). Enter it in the web UI, or call
  [`POST /api/v1/auth/setup`](../../api/auth/#first-start).
- Passwords are hashed with **Argon2id** (19 MiB memory, 2 iterations,
  1 lane). Hashing runs on a separate pool, at most 4 at a time, so login
  bursts cannot stall ingest.
- A successful Basic check is cached for 5 minutes. UI sessions last
  12 hours in an HttpOnly, SameSite=Strict cookie (Secure over HTTPS).

## Credentials

| Where | How |
|---|---|
| REST | `Authorization: Bearer kx_...`, or Basic with `admin` or a [user](../../security/acl/#users) and their password, or Basic with any user name and an API key as the password |
| Web UI | Login form, then the `kairox_session` cookie |

## Where security data lives

Security records (the admin password hash, users, groups, rules and API key records) are JSON
values in the Cassandra table `kairos_security.kv`, read and written at
LOCAL_QUORUM in the write datacenter. With the memory backend they live in
`<data_dir>/security.json` (mode 0600).

Every node caches the records and reloads them every 30 seconds, so a key
revoked on one node stops working on every node within 30 seconds.

Changes, sign-ins and refused requests go to the [audit log](../../security/audit/).

## Defence in depth

- Security headers on every response, HSTS over HTTPS
- TLS for HTTP and Cassandra (see [TLS](../../security/tls/))
- A hardened systemd unit with no capabilities (see [systemd](../../install/systemd/))
- Ingest limits on name lengths and tag counts

## What comes next

| Phase | Feature |
|---|---|
| 3 | Node-to-node mutual TLS |
| 4 | Tag conditions in ACL rules, client-certificate login, per-user query limits, electronic signatures, IEC 62443 SL2 readiness review |

LDAP and OIDC are out of scope for now.
