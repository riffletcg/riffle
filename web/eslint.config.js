import {defineConfig} from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import gts from 'gts';
import tseslint from 'typescript-eslint';

export default defineConfig([
  {
    ignores: [
      '.svelte-kit/',
      '.wrangler/',
      'node_modules/',
      'playwright-report/',
      'test-results/',
    ],
  },
  ...gts,
  {
    // The shared style expects its own config files to be CommonJS.
    files: ['*.config.js'],
    languageOptions: {sourceType: 'module'},
  },
  {
    // The service worker is typed by its own project, which the site's leaves out.
    files: ['src/service-worker/**/*.ts'],
    languageOptions: {
      parserOptions: {project: './src/service-worker/tsconfig.json'},
    },
  },
  // A component's script is TypeScript, read by the Svelte parser set below.
  {files: ['**/*.svelte'], extends: [tseslint.configs.recommended]},
  ...svelte.configs.recommended,
  ...svelte.configs.prettier,
  {
    // A runes module, such as `state.svelte.ts`, is TypeScript read by the same parser.
    files: ['**/*.svelte', '**/*.svelte.ts'],
    languageOptions: {parserOptions: {parser: tseslint.parser}},
    // The type checker knows the browser's names; this rule does not.
    rules: {'no-undef': 'off'},
  },
]);
