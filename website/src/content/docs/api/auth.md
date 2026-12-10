---
title: Auth and API key endpoints
description: First-start setup, login, password change and API key management over REST.
---

These endpoints back the web UI's setup, login and security pages. Anything
the UI does can be scripted with them.

| Method | Path | Body | Needs |
|---|---|---|---|
| `GET` | `/api/v1/auth/status` | | none |
| `POST` | `/api/v1/auth/setup` | `{"token": "...", "password": "..."}` | setup token |
| `POST` | `/api/v1/auth/login` | `{"username": "admin", "password": "..."}` | none |
| `POST` | `/api/v1/auth/logout` | | session |
| `POST` | `/api/v1/auth/password` | `{"current": "...", "new": "..."}` | admin |
| `GET` | `/api/v1/apikeys` | | admin |
| `POST` | `/api/v1/apikeys` | `{"name": "...", "permission": "read" \| "write" \| "read_write"}` | admin |
| `DELETE` | `/api/v1/apikeys/{id}` | | admin |

## First start

With no admin password stored, the node logs a one-time token:

```text
WARN setup_token=Qm9... no admin password is set: open the web UI, or POST /api/v1/auth/setup with this token, to set it
```

```sh
curl -X POST localhost:8080/api/v1/auth/setup \
  -H 'Content-Type: application/json' \
  -d '{"token":"Qm9...","password":"a long passphrase"}'
```

The node re-reads the security store before saving, so a password already
set on another node is never overwritten. If the store cannot be read at
start (for example Cassandra is down), no token is issued until it can.

## Login

`POST /api/v1/auth/login` checks the password and sets the `kairox_session`
cookie (HttpOnly, SameSite=Strict, Secure over HTTPS) for 12 hours. The
`username` defaults to `admin`.

## API keys

```sh
curl -u admin:"$ADMIN_PASSWORD" -X POST localhost:8080/api/v1/apikeys \
  -H 'Content-Type: application/json' \
  -d '{"name":"plant-gateway-01","permission":"write"}'
```

The response contains the key (`kx_...`) **once**. Store it safely; KairoX
keeps only its SHA-256 hash. See [API keys](../../security/api-keys/).
