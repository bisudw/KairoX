---
title: API keys
description: Create, use and revoke API keys for collectors, dashboards and scripts.
---

API keys let machines talk to KairoX without the admin password. Give each
collector, gateway or dashboard its own key so you can revoke one without
touching the others.

## Format and storage

- A key is `kx_` followed by 32 random bytes, encoded as text.
- It is shown **once**, when created. KairoX stores only its SHA-256 hash,
  name and permission.
- Each key has one permission: `read`, `write` or `read_write`.

## Create a key

In the web UI, open **Security → API keys → New key**. Or with curl:

```sh
curl -u admin:"$ADMIN_PASSWORD" -X POST localhost:8080/api/v1/apikeys \
  -H 'Content-Type: application/json' \
  -d '{"name":"grafana-readonly","permission":"read"}'
```

## Use a key

```sh
# REST, Bearer
curl -H "Authorization: Bearer kx_..." localhost:8080/api/v1/metricnames

# REST, Basic (for clients that only support Basic): any user name, key as password
curl -u reader:kx_... localhost:8080/api/v1/metricnames
```

```text
# telnet, first line
auth kx_...
put boiler.temp 1700000000 482.6 site=north
```

## List and revoke

```sh
curl -u admin:"$ADMIN_PASSWORD" localhost:8080/api/v1/apikeys
curl -u admin:"$ADMIN_PASSWORD" -X DELETE localhost:8080/api/v1/apikeys/<id>
```

Revocation reaches every node within 30 seconds and also closes telnet
connections that logged in with the key.

## Performance

Key checks are cached in memory on each node. A benchmark in the repository
compares REST write throughput with authentication on and off.
