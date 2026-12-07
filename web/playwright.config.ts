import {defineConfig, devices} from '@playwright/test';

/**
 * One build is served twice by the local Workers runtime: as it is released,
 * and again with the made-up test languages offered.
 */
export const servers = {
  released: 'http://localhost:8791',
  languages: 'http://localhost:8792',
};

function serve(name: keyof typeof servers, ...flags: string[]) {
  const port = Number(new URL(servers[name]).port);
  const command = [
    // Each server's bucket is given the made-up datasets first.
    `node tests/e2e/seed.ts .wrangler/${name} &&`,
    'pnpm exec wrangler dev',
    `--port ${port}`,
    // Requests keep this server's address, not the domain the site is deployed at.
    `--local-upstream localhost:${port}`,
    // Each server keeps its own debugger port and its own local state.
    `--inspector-port ${port + 1000}`,
    `--persist-to .wrangler/${name}`,
    ...flags,
  ].join(' ');
  return {command, url: servers[name], reuseExistingServer: false};
}

const released = serve('released');

/** The test files that start the stand-in service. */
const serviceFiles = [
  'sign-in.spec.ts',
  'search.spec.ts',
  'collection.spec.ts',
  'lists.spec.ts',
  'overlays.spec.ts',
  'events.spec.ts',
  'trades.spec.ts',
];

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // A shared runner is sometimes slow; a test that passes on a retry is reported as flaky.
  retries: process.env.CI ? 2 : 0,
  reporter: 'list',
  use: {baseURL: servers.released},
  // The stand-in service listens on one port, so the files that start it run
  // one after another, each in a project of its own.
  projects: [
    {
      name: 'chromium',
      use: devices['Desktop Chrome'],
      testIgnore: serviceFiles,
    },
    ...serviceFiles.map((file, at) => ({
      name: file,
      use: devices['Desktop Chrome'],
      testMatch: file,
      dependencies: at ? [serviceFiles[at - 1]] : [],
    })),
  ],
  // The servers start in this order, so the build is done before either runs.
  webServer: [
    {...released, command: `pnpm build && ${released.command}`},
    serve('languages', '--var PSEUDO_LOCALES:1'),
  ],
});
