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
    },
  },
  server: {
    host: true,
    port: 5173,
    proxy: {
      '/api': { target: 'http://127.0.0.1:3002', changeOrigin: true, ws: true },
      '/save-message': { target: 'http://127.0.0.1:3002', changeOrigin: true },
      '/uploads': { target: 'http://127.0.0.1:3002', changeOrigin: true },
    },
  },
  plugins: [react(), tailwindcss()],
  build: {
    outDir: 'dist',
    chunkSizeWarningLimit: 600,
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes('node_modules/framer-motion/') || id.includes('node_modules/gsap/')) {
            return 'vendor-motion';
          }
        },
      },
    },
  },
});
