import {defineConfig, devices} from '@playwright/test';

/** The built pages, served on this computer under the program's own policy. */
export const pages = 'http://localhost:1421';

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  reporter: 'list',
  use: {baseURL: pages},
  // The program shows its pages in the system's own web view: WebView2, which is
  // Chromium, on Windows, and WebKit on macOS and Linux.
  projects: [
    {name: 'chromium', use: devices['Desktop Chrome']},
    {name: 'webkit', use: devices['Desktop Safari']},
  ],
  webServer: {
    command: 'pnpm build && pnpm exec vite preview',
    url: pages,
    reuseExistingServer: false,
  },
});
