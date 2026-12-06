import {defineConfig} from 'eslint/config';
import svelte from 'eslint-plugin-svelte';
import gts from 'gts';
import tseslint from 'typescript-eslint';

export default defineConfig([
  {
    ignores: [
      'crates/',
      'node_modules/',
      'playwright-report/',
      'test-results/',
      'ui/dist/',
    ],
  },
  ...gts,
  {
    // The shared style expects its own config files to be CommonJS.
    files: ['*.config.js'],
    languageOptions: {sourceType: 'module'},
  },
  // A component's script is TypeScript, read by the Svelte parser set below.
  {files: ['**/*.svelte'], extends: [tseslint.configs.recommended]},
  ...svelte.configs.recommended,
  ...svelte.configs.prettier,
  {
    files: ['**/*.svelte'],
    languageOptions: {parserOptions: {parser: tseslint.parser}},
  },
]);
