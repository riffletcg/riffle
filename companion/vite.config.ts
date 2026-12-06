import {readFileSync} from 'node:fs';
import {svelte} from '@sveltejs/vite-plugin-svelte';
import {defineConfig} from 'vite';

/** The content security policy the program gives its pages, as one header. */
function policy(): string {
  const settings = JSON.parse(
    readFileSync(
      new URL('crates/app/tauri.conf.json', import.meta.url),
      'utf8',
    ),
  ) as {app: {security: {csp: Record<string, string>}}};
  return Object.entries(settings.app.security.csp)
    .map(([directive, sources]) => `${directive} ${sources}`)
    .join('; ');
}

// The pages are built into files the program carries. Nothing is fetched when they run.
export default defineConfig({
  root: 'ui',
  plugins: [svelte({compilerOptions: {runes: true}})],
  clearScreen: false,
  server: {port: 1420, strictPort: true},
  // The built pages are tried under the same policy the program holds them to.
  preview: {
    port: 1421,
    strictPort: true,
    headers: {'Content-Security-Policy': policy()},
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    modulePreload: {polyfill: false},
    rollupOptions: {input: ['ui/index.html', 'ui/overlay.html']},
  },
});
