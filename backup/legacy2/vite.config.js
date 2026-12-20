import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import path from 'path';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'url';
import pdfAssetsPlugin from './vitePdfAssetsPlugin.js';
import telemetryConfigPlugin from './viteTelemetryConfigPlugin.js';

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const repo = path.resolve(__dirname, '../..');

export default defineConfig({
    // Preserve the existing local telemetry settings without copying credentials into the backup.
    envDir: path.basename(__dirname) === 'legacy2' && existsSync(path.join(repo, 'Cargo.toml'))
        && !existsSync(path.join(__dirname, '.env.local')) ? repo : __dirname,
    plugins: [react(), pdfAssetsPlugin(), telemetryConfigPlugin()],
  base: './',
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
      '@components': path.resolve(__dirname, './src/components'),
      '@tabs': path.resolve(__dirname, './src/tabs'),
      '@utils': path.resolve(__dirname, './src/utils'),
      '@i18n': path.resolve(__dirname, './src/i18n'),
      '@styles': path.resolve(__dirname, './src/styles'),
    },
  },
  server: {
    host: '127.0.0.1',
    port: 5173,
    strictPort: true,
  },
  build: {
    outDir: 'dist',
    assetsDir: 'assets',
    chunkSizeWarningLimit: 650,
  },
});
