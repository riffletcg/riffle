import {defineConfig, devices} from '@playwright/test';

/**
 * One build is served twice by the local Workers runtime: as it is released,
 * and again with the made-up test languages offered. A third build shows the
 * games whose pages wait for their publishers, from a copy of its own, with
 * the test languages offered too.
 */
export const servers = {
  released: 'http://localhost:8791',
  languages: 'http://localhost:8792',
  legion: 'http://localhost:8793',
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
// The gated build is copied aside before the released build replaces it.
const gated = '.wrangler/legion-site';
const legion = serve(
  'legion',
  `--config ${gated}/worker/wrangler.json`,
  '--var PSEUDO_LOCALES:1',
);

/**
 * The test files that start the stand-in service. It listens on one port, so
 * they run one at a time, each starting its own; the other tests run beside
 * them, and a test finds the requests its own pages made by what only they
 * carry.
 */
const serviceFiles = [
  'sign-in.spec.ts',
  'search.spec.ts',
  'collection.spec.ts',
  'lists.spec.ts',
  'overlays.spec.ts',
  'events.spec.ts',
  'trades.spec.ts',
  'moderation.spec.ts',
  'social.spec.ts',
  'cards.spec.ts',
  'player.spec.ts',
  'signed-in.spec.ts',
];

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  // A shared runner is sometimes slow; a test that passes on a retry is reported as flaky.
  retries: process.env.CI ? 2 : 0,
  reporter: 'list',
  use: {baseURL: servers.released},
  projects: [
    {
      name: 'chromium',
      use: devices['Desktop Chrome'],
      testIgnore: serviceFiles,
    },
    {
      name: 'service',
      use: devices['Desktop Chrome'],
      testMatch: serviceFiles,
      workers: 1,
    },
  ],
  // The servers start in this order, so each build is done before its server
  // runs, and the build the other tests read is the released one.
  webServer: [
    {
      ...legion,
      command: `VITE_RIFFLE_GAMES=swl pnpm build && mkdir -p ${gated} && cp -R .svelte-kit/cloudflare/. ${gated}/ && ${legion.command}`,
    },
    {
      ...released,
      command: `VITE_RIFFLE_GAMES= pnpm build && ${released.command}`,
    },
    serve('languages', '--var PSEUDO_LOCALES:1'),
  ],
});
