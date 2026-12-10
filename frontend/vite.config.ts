import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// The Rust server (cargo run) listens on :8080. In dev, Vite serves the UI
// on :5173 and proxies API calls to it. In production the built files in
// dist/ are served by the server itself from /usr/share/kairox/ui.
export default defineConfig({
  plugins: [react()],
  server: {
    proxy: {
      '/api': 'http://localhost:8080',
    },
  },
  test: {
    environment: 'node',
  },
})
