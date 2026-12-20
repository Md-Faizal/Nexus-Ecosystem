import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import tailwindcss from '@tailwindcss/vite'
import { resolve } from 'path'
import { fileURLToPath } from 'url'

const __dirname = fileURLToPath(new URL('.', import.meta.url))

export default defineConfig({
  resolve: {
    alias: {
      '@nexus/ui': resolve(__dirname, '../../packages/nexus-ui/src'),
      react: resolve(__dirname, 'node_modules/react'),
      'react-dom': resolve(__dirname, 'node_modules/react-dom'),
      'framer-motion': resolve(__dirname, 'node_modules/framer-motion'),
    },
    dedupe: ['react', 'react-dom', 'framer-motion'],
  },
  server: {
    host: true,
    port: 5176,
    open: '/account.html',
    proxy: {
      '/api': { target: 'http://127.0.0.1:3002', changeOrigin: true, ws: true },
      '/uploads': { target: 'http://127.0.0.1:3002', changeOrigin: true }
    }
  },
  plugins: [react(), tailwindcss()],
  build: {
    outDir: 'dist-account',
    assetsDir: 'account-assets',
    emptyOutDir: true,
    rollupOptions: {
      input: {
        account: resolve(__dirname, 'account.html')
      }
    }
  }
})
