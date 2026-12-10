# 0005. Web UI with npm, React, Vite and Tabler

- Status: Accepted
- Date: 2026-12-10

## Context

KairosDB has a jQuery query page and Angular rollup pages. KairoX needs those
plus cluster, security, settings and connector pages.

## Decision

- Single-page app in `frontend/`, built with npm.
- React + TypeScript on Vite.
- Tabler (`@tabler/core`, Bootstrap 5, MIT) for the look, with
  `react-bootstrap` components; light and dark mode.
- `@tanstack/react-query` for server state, `react-router` for pages,
  `uplot` for charts, `openapi-typescript` types generated from the server's
  OpenAPI spec (`utoipa`), `vitest` and `playwright` for tests.
- The UI uses only the public REST API and is served as static files by
  the Rust server (`/usr/share/kairox/ui` in production).

## Consequences

Anything the UI does can be scripted. The OpenAPI spec becomes a contract.
