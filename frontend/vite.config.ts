import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import { fileURLToPath, URL } from 'node:url'

// In development, `skillsarena serve` runs the API on :8490 and Vite proxies
// to it, so the app is same-origin (cookies and CSRF checks work as in production).
const api = process.env.SKILLSARENA_DEV_API ?? 'http://127.0.0.1:8490'

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  server: {
    port: 5173,
    proxy: {
      '/v1': { target: api, ws: true },
      '/healthz': { target: api },
    },
  },
  build: {
    chunkSizeWarningLimit: 800,
  },
})
