import { defineConfig } from 'vite';

// Set BASE_PATH (for example /Mchose-Control/) when deploying to a GitHub
// Pages project site. Local development and root-hosted deployments use "/".
export default defineConfig({
  base: process.env.BASE_PATH || '/',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
  },
});
