# The second capture

Some feeds cannot be asked again: a price list is replaced by the next one, and a day the collecting machine cannot reach the source is a day of prices lost. The second capture is a small collector on another network that covers those feeds while the collecting machine is away.

Every five minutes it reads the heartbeat the collecting machine writes. A feed whose `due_by` has passed is asked once in each slot, with the same `User-Agent`, `Accept`, and `Accept-Encoding` the collecting machine sends, only at an `https` address on a host its source names, and without following a redirect. The body is kept in the Worker's bucket as it came, and the exchange it came in is written beside it, last. A try that keeps nothing is written down as a miss, with when the feed may be tried again. The collecting machine copies what the Worker kept home each night.

[Set up the second capture](../../docs/how-to/set-up-the-second-capture.md) describes all of it: the heartbeat's format, how the feeds are chosen, the keys in the bucket, and how the captures come home.

| File               | What it holds                                                                                                                           |
| ------------------ | --------------------------------------------------------------------------------------------------------------------------------------- |
| `src/index.ts`     | The Worker: one tick for each start of the timer.                                                                                       |
| `src/capture.ts`   | The tick: which feeds to ask, the asking, and what is kept.                                                                             |
| `src/plan.ts`      | What follows from the heartbeat with nothing asked: the slots, the keys, the hosts allowed, and when a failed feed may be tried again.  |
| `src/store.ts`     | How a body of unknown length goes into the bucket in parts as it arrives, so a file far larger than the Worker's memory passes through. |
| `proof/measure.ts` | The script that measures one real run on Cloudflare.                                                                                    |

## Bindings

| Name             | Kind                              | What it holds                                                                                                  |
| ---------------- | --------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `HEARTBEAT`      | R2 bucket `riffle-heartbeat`      | The heartbeat, written by the collecting machine. The Worker only reads it.                                    |
| `CAPTURES`       | R2 bucket `riffle-second-capture` | The Worker's own bucket, which a lock rule holds against change for ninety days.                               |
| `HEARTBEAT_KEY`  | variable, in `wrangler.jsonc`     | `heartbeat.json`: the heartbeat's key in its bucket.                                                           |
| `ANSWER_SECONDS` | variable, in `wrangler.jsonc`     | `60`: how long a source is given to begin its answer. A long body may then take as long as the run is allowed. |

It has no secrets. The timer is `*/5 * * * *`, which `src/plan.ts` names as `TICK` too. The `proof` environment in `wrangler.jsonc` is a Worker and two buckets of the measurement's own, `riffle-heartbeat-proof` and `riffle-second-capture-proof`, so measuring touches nothing real.

## Test it

From `workers/`, after `pnpm install`:

```sh
pnpm exec vitest run second-capture
```

The rules in `src/plan.ts` and the parted upload in `src/store.ts` are tested alone. The Worker's tests run it in Cloudflare's local runtime with its buckets held in memory, write the heartbeat themselves, and answer every request it sends, bodies of tens of mebibytes included.

## Deploy it

Deploying needs the project's Cloudflare account, so the maintainer does it. The commands are in [Once, on Cloudflare](../../docs/how-to/set-up-the-second-capture.md#once-on-cloudflare): make the two buckets, lock the Worker's bucket and set its lifecycle, deploy with `pnpm exec wrangler deploy -c second-capture/wrangler.jsonc`, and make the two R2 tokens the collecting machine holds.

## The measurement not yet made

`proof/measure.ts` has never been run against Cloudflare. Whether a file of several hundred megabytes passes through the Worker within the free plan's limit on processor time is unknown until it is, and the answer decides whether the Worker stays on the free plan. The tests show that a large body is passed through in parts with no more than a part held, but not how much processor time Cloudflare counts for it.

The script needs the account, so the maintainer runs it, following [Measure the plan's limits](../../docs/how-to/set-up-the-second-capture.md#measure-the-plans-limits). It writes a heartbeat that says one feed was missed into the proof's bucket, watches the proof Worker's next run, prints its outcome, processor time, and elapsed time, and then writes a heartbeat with no feeds. Only its reader of the log stream is tested, in `tests/proof.test.ts`.
