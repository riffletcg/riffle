# Riffle's Workers

The Cloudflare Workers that are not the website. Each runs on a five-minute timer and serves no requests of its own.

| Folder                                        | What it does                                                                                                                                                                                          |
| --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [`second-capture/`](second-capture/README.md) | A collector on another network for the feeds that cannot be asked again. It asks a feed only when the collecting machine has missed it, and keeps what it gets in a bucket of its own.                |
| [`prober/`](prober/README.md)                 | Asks the service's health route from outside the service, and tells the hosted monitor each time the answer is good.                                                                                  |
| `shared/src/`                                 | Code both Workers bundle.                                                                                                                                                                             |
| `testing/`                                    | Runs a Worker for the tests in Cloudflare's local runtime: its code bundled, its bindings read from its own `wrangler.jsonc` and held in memory, and every request it sends out answered by the test. |

## Check them

It needs Node 24 or later and pnpm. It needs no Cloudflare account. From `workers/`:

```sh
pnpm install
pnpm lint
pnpm check
pnpm test
```

- `pnpm lint` runs ESLint with the gts rules, and Prettier.
- `pnpm check` runs TypeScript twice: `tsconfig.json` checks what runs on Cloudflare against the Workers runtime's types, and `tsconfig.tests.json` checks the tests, their helper, and the second capture's proof script against Node's.
- `pnpm test` runs every Worker's tests with Vitest. Nothing is deployed and no network is used. `pnpm exec vitest run prober` runs one Worker's.

`pnpm-workspace.yaml` installs a new version of a dependency only once it has been public for seven days, and Wrangler is pinned to one version.

## Deploy them

Deploying needs the project's Cloudflare account, so the maintainer does it. Each Worker's README gives its steps. Nothing in this folder deploys on its own, and CI only checks it. Every `wrangler.jsonc` sets `send_metrics` to `false`, so Wrangler sends Cloudflare nothing about how it is used.
