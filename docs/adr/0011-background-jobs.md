# 0011. Background jobs for export, import and backup

- Status: Accepted
- Date: 2026-12-10

## Context

Users need to take data out (a range of metrics for an analyst, a move to
another server), bring data in (KairosDB exports, CSV from other systems)
and keep the security setup safe. These can take minutes or hours, so they
cannot run inside one HTTP request, and they must not slow ingestion or
queries. A Cassandra snapshot alone is not enough: it is all-or-nothing,
tied to Cassandra's version and unreadable elsewhere.

## Decision

- A job framework in its own crate, `kairox-jobs`. A job is started over
  the REST API (the UI's Jobs page), queued, run at low priority, and
  reports progress; it can be cancelled. Its record is a small JSON
  document in `<keyspace>.jobs` (Cassandra) or `jobs.json` (memory
  backend), so the job list survives restarts and a job interrupted by a
  restart runs again from the beginning. Exports and imports are
  idempotent (same series and timestamp overwrites), so a rerun is safe.
- Files live under `[jobs] dir` (default `<data_dir>/jobs`), one directory
  per job, and are deleted with the job after `retention_days` (default
  7). That is the "download link that expires".
- Low priority: `max_concurrent` jobs at once (default 1) and a points per
  second budget per job (default 500,000).
- Formats: JSON lines in KairosDB's own export layout (importable by
  KairosDB too), CSV, and Parquet written with the `parquet` crate's
  column writer, without arrow, to keep builds small. zstd or gzip for the
  text formats; Parquet compresses inside. Every export has a manifest with
  point counts and the SHA-256 of the data file.
- Imports go through the same parser as `POST /api/v1/datapoints`, so the
  rules, quality codes and permissions are the same. Invalid records are
  skipped and reported; a dry run only checks.
- The configuration backup is one file encrypted with AES-256-GCM under an
  Argon2id key from a passphrase that is never stored. It holds the
  security records and the config file. A restore shows which records it
  adds, changes and removes, and applies only after the admin types
  `RESTORE`. The config file is shown, never written.
- A job belongs to whoever started it; only the admin sees everyone's.
  Exports need read access, imports write access, backups and restores
  admin.

## Consequences

- One small crate adds export, import and backup without touching the
  ingest or query hot paths.
- Job files on local disk are only downloadable from the node that ran
  the job. With several UI nodes, point `[jobs] dir` at a shared volume,
  or set `[jobs] storage` (added later, below).
- Amendment (2026-12-11): job files can live in object storage (S3 and
  S3-compatible, Azure Blob, GCS, or a mounted directory) through the
  `object_store` crate. Jobs still write under `[jobs] dir` and upload the
  finished files, so `dir` needs room for the largest file. Exports can be
  encrypted with a passphrase in a streaming chunked format (AES-256-GCM,
  STREAM construction, Argon2id key, a key check that tells a wrong
  passphrase from a damaged file). Like backup passphrases, export and
  import passphrases are never stored, so such a job interrupted by a
  restart fails instead of rerunning; encrypted export schedules keep
  theirs with the security records (ADR 0012).
- Not yet: resuming from a
  checkpoint instead of rerunning, per-metric ACL checks (with the ACL in
  phase 2), audit log entries (with the audit log), and Cassandra snapshot
  backup (phase 3).
