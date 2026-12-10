import {defineConfig} from 'vitest/config';
import {engineVersion} from './engine-version.ts';

export default defineConfig({
  plugins: [engineVersion()],
  test: {include: ['tests/unit/**/*.test.ts']},
});
