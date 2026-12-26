import { defineConfig } from 'vite';

// Set BASE_PATH when deploying to a GitHub Pages project site (for example
// /Mchose-Control/). User/organization sites such as mchose-control.github.io,
// local development, and other root-hosted deployments use "/".
export default defineConfig({
  base: process.env.BASE_PATH || '/',
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
  },
});
