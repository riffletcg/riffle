import {defineConfig} from 'eslint/config';
import gts from 'gts';

export default defineConfig([
  {ignores: ['.wrangler/', 'node_modules/']},
  ...gts,
  {
    // What runs on Cloudflare and what runs here are checked as two programs.
    files: ['**/*.ts'],
    languageOptions: {
      parserOptions: {project: ['./tsconfig.json', './tsconfig.tests.json']},
    },
  },
  {
    // The shared style expects its own config files to be CommonJS.
    files: ['*.config.js'],
    languageOptions: {sourceType: 'module'},
  },
]);
