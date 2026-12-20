import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';
import { resolve } from 'path';
import { fileURLToPath } from 'url';

const __dirname = fileURLToPath(new URL('.', import.meta.url));
const root = resolve(__dirname, '../..');

export default defineConfig({
  resolve: {
    alias: {
      '@nexus/ui': resolve(root, 'packages/nexus-ui/src'),
      '@nexus/auth': resolve(root, 'packages/nexus-auth/src'),
      react: resolve(root, 'node_modules/react'),
      'react-dom': resolve(root, 'node_modules/react-dom'),
      'framer-motion': resolve(root, 'node_modules/framer-motion'),
    },
    dedupe: ['react', 'react-dom', 'framer-motion'],
  },
  server: {
    host: true,
    port: 5176,
    proxy: {
      '/api': { target: 'http://127.0.0.1:3002', changeOrigin: true, ws: true },
      '/uploads': { target: 'http://127.0.0.1:3002', changeOrigin: true },
    },
  },
  plugins: [react(), tailwindcss()],
  build: {
    outDir: 'dist',
    assetsDir: 'account-assets',
    emptyOutDir: true,
  },
});
