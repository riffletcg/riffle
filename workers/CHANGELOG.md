# Changelog

All notable changes to Riffle's Cloudflare Workers that are not the website, newest first. Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow [Semantic Versioning](https://semver.org/) (0.x: anything may change at a minor bump). The version is `package.json`'s.
A release is tagged `workers/v<version>`. Work in progress goes under **Unreleased**.

## [Unreleased]

### Added

- The second capture, under `second-capture/`: a collector on another network for the feeds that cannot be asked again. Every five minutes it reads the heartbeat the collecting machine writes, and asks a feed whose `due_by` has passed once in each slot, with the `User-Agent`, `Accept`, and `Accept-Encoding` the collecting machine sends, only at an `https` address on a host its source names, and without following a redirect. It keeps the body in its own bucket as it came, in parts as it arrives, with the exchange it came in written beside it, last, and writes down a try that keeps nothing as a miss, with when the feed may be tried again. A heartbeat time it cannot read does not end the tick.
- The prober, under `prober/`: every five minutes it asks the service's health route at `https://api.riffle.gg/v1/health` (`HEALTH_URL`), sending `User-Agent: riffle-prober (+https://github.com/riffletcg/riffle)` and `Accept: application/json`, and tells the hosted monitor when the answer is good, so the monitor raises the alarm when the service is down, when the prober cannot reach it, and when the prober stops running.
- `shared/src/`, the code both Workers bundle, and `testing/`, which runs a Worker for the tests in Cloudflare's local runtime, its bindings held in memory and every request it sends answered by the test.
- A README for the folder and for each Worker: what it does, its bindings and secrets, how to test it, and how the maintainer deploys it.
- Checks that need no Cloudflare account: ESLint with the gts rules, Prettier, TypeScript against the Workers runtime's types and Node's, and Vitest. Every `wrangler.jsonc` sets `send_metrics` to `false`, a new version of a dependency is installed only once it has been public for seven days, and Wrangler is pinned.
