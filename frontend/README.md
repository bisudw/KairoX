# KairoX web UI

React + TypeScript on Vite, styled with [Tabler](https://tabler.io/) (Bootstrap 5)
through `react-bootstrap`. See [ADR 0005](../docs/adr/0005-frontend-react-vite-tabler.md).

```sh
npm install
npm run dev      # http://localhost:5173, proxies /api to the server on :8080
npm run lint     # oxlint
npm test         # vitest
npm run build    # type-check and build into dist/
```

## Layout

```
src/
  api/          typed client for the KairoX REST API
  components/   layout and shared components
  pages/        one file per route: query, rollups, cluster, security, settings
```

Pages other than the query explorer are placeholders that list what each
phase adds (see docs/features.md).
