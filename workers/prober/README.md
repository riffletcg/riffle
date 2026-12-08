# The prober

The prober watches the service from outside it. Every five minutes it asks the service's health route, `/v1/health`, and when the answer is good it asks the address of its own check on the hosted monitor. Otherwise it writes why to its log and tells the monitor nothing, so the monitor raises the alarm when the service is down, when the prober cannot reach it, and when the prober itself stops running.

- It sends `User-Agent: riffle-prober (+https://github.com/riffletcg/riffle)` and `Accept: application/json`. The service refuses with `400` any request that lacks either, its health route included.
- A good answer is any `2xx` status within `ANSWER_SECONDS`. A redirect is not followed, and counts as not well.
- The health route answers without touching the database, so a good answer means the program is running and reachable. Whether the database answers and a release is loaded is `/v1/ready`'s to say.
- When the monitor refuses to be told, the run ends with an error, which shows in the Worker's logs. Its message leaves out the check's address, which is a secret.

The code is `src/index.ts`, and its tests are `tests/worker.test.ts`.

## Bindings

| Name             | Kind                          | What it holds                                                                                                                      |
| ---------------- | ----------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| `HEALTH_URL`     | variable, in `wrangler.jsonc` | `https://api.riffle.gg/v1/health`: the health route on the API's public host, which the service's `PUBLIC_URL` names.              |
| `ANSWER_SECONDS` | variable, in `wrangler.jsonc` | `10`: how long the service, and then the monitor, is given to answer.                                                              |
| `CHECK_URL`      | secret                        | The address of this prober's check on the hosted monitor. It is never written in a file. Until it is set, the prober asks nothing. |

The timer is `*/5 * * * *`, and the Worker's logs are kept by Cloudflare's observability.

## Test it

From `workers/`, after `pnpm install`:

```sh
pnpm exec vitest run prober
```

The tests run the Worker in Cloudflare's local runtime with the bindings its `wrangler.jsonc` names, set `CHECK_URL` themselves, and answer every request it sends. They check what it asks, in which order, with which headers, and how each run ends.

## Deploy it

Deploying needs the project's Cloudflare account, so the maintainer does it, once the service answers at `https://api.riffle.gg`. A prober deployed before then has the monitor raise the alarm from its first run. From `workers/`, after `pnpm install`:

1. Make a check on the hosted monitor that expects a ping every five minutes.
2. Deploy the Worker. Until the next step it asks nothing.

   ```sh
   pnpm exec wrangler deploy -c prober/wrangler.jsonc
   ```

3. Give it the check's address. Wrangler asks for the value, so it never appears in the shell's history.

   ```sh
   pnpm exec wrangler secret put CHECK_URL -c prober/wrangler.jsonc
   ```
