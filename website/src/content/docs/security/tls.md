---
title: TLS
description: HTTPS, telnet TLS and TLS to Cassandra.
---

KairoX uses **rustls** with the **aws-lc-rs** crypto provider and supports
TLS 1.2 and 1.3 on every connection: HTTP, telnet and Cassandra. Certificates
and keys are PEM files.

## HTTPS

```toml
[http]
listen = "0.0.0.0:8443"

[http.tls]
cert_file = "/etc/kairox/tls/server.pem"   # leaf first, then intermediates
key_file  = "/etc/kairox/tls/server.key"
```

- With TLS set, the port serves HTTPS only.
- Responses carry `Strict-Transport-Security` and the session cookie is
  marked `Secure`.
- After renewing certificates, reload without a restart:

```sh
sudo systemctl reload kairox    # sends SIGHUP
```

### Let's Encrypt with certbot

```sh
sudo certbot certonly --standalone -d historian.example.com
sudo install -d -o root -g kairox -m 750 /etc/kairox/tls
sudo cp /etc/letsencrypt/live/historian.example.com/fullchain.pem /etc/kairox/tls/server.pem
sudo cp /etc/letsencrypt/live/historian.example.com/privkey.pem  /etc/kairox/tls/server.key
sudo chgrp kairox /etc/kairox/tls/* && sudo chmod 640 /etc/kairox/tls/*
sudo systemctl reload kairox
```

Add the copy and reload steps to a certbot deploy hook to automate renewals.

## Telnet

```toml
[telnet.tls]
cert_file = "/etc/kairox/tls/server.pem"
key_file  = "/etc/kairox/tls/server.key"
```

The port then accepts only TLS. Test with:

```sh
openssl s_client -connect historian.example.com:4242 -quiet
```

## Cassandra

```toml
[storage.cassandra.tls]
ca_file   = "/etc/kairox/tls/cassandra-ca.pem"
# mutual TLS (optional)
cert_file = "/etc/kairox/tls/client.pem"
key_file  = "/etc/kairox/tls/client.key"
verify_hostname = true
```

- `ca_file` is the CA that signed the Cassandra node certificates.
- Set `verify_hostname = false` only when node certificates have no SAN for
  the address KairoX connects to (common with IP-only clusters). The chain is
  still verified.
- On the Cassandra side, enable `client_encryption_options` in
  `cassandra.yaml`; set `require_client_auth: true` for mutual TLS.

## A private CA for testing

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
  -keyout ca.key -out ca.pem -days 365 -subj "/CN=KairoX test CA"
openssl req -newkey ec -pkeyopt ec_paramgen_curve:P-256 -nodes \
  -keyout server.key -out server.csr -subj "/CN=historian.local"
openssl x509 -req -in server.csr -CA ca.pem -CAkey ca.key -CAcreateserial \
  -out server.pem -days 365 \
  -extfile <(printf "subjectAltName=DNS:historian.local,IP:127.0.0.1")
```

## Coming later

Node-to-node mutual TLS arrives with clustering in phase 3, and
client-certificate login in phase 4.
