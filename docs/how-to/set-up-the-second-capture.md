# Set up the second capture

Some feeds cannot be asked again: a price list is replaced by the next one, and a day the collecting machine cannot reach the source is a day of prices lost. The second capture is a small collector on another network, a Cloudflare Worker on a timer, that covers those feeds while the collecting machine is away. It asks a feed only when the collecting machine has missed it, so while everything is well each source sees one client. This page sets it up, says how its captures come home, and describes the measurement that decides which Cloudflare plan it needs.

The code is in `workers/`: the second capture in `workers/second-capture/`, and the service's prober, a second Worker described at the end, in `workers/prober/`.

## How it works

1. Every fifteen minutes, and after any collector ends well, the `heartbeat` job writes a small object, the heartbeat, into a bucket. For each covered feed it says when the collecting machine last asked it and when, with no newer heartbeat, the feed has been missed (`due_by`).
2. Every five minutes the Worker reads the heartbeat. A feed whose `due_by` is still to come is left alone. A feed past it is asked once, and what comes back is kept in the Worker's own bucket: the body as it came, and beside it the exchange it came in. The Worker computes nothing over a body.
3. Each night the `reconcile` job copies what the Worker kept to the collecting machine and brings it into the capture store through the same writer every capture goes through, marked as captured by `worker`.

While the collecting machine stays away, time is cut into slots that begin at `due_by` and last `every_seconds` each. The Worker keeps a feed once in each slot.

## Choose the feeds

A source's table in `curation/sources/<name>.toml` lists the feeds the second capture covers, by a pattern of their names:

```toml
second_capture = [
  { feed = "pricelist" },
  { feed = "bulk/default_cards", via = { feed = "bulk-data", list = "data", where = { type = "default_cards" }, keys = ["jsonl_download_uri", "download_uri"] } },
]
```

`via` is for a feed whose address changes and is named by another feed of the same source. That feed is a JSON document; in its list under `list`, the first entry whose fields equal `where` gives the address, under the first of `keys` it holds as text. The Worker keeps the index too.

A covered feed appears in the heartbeat once the collecting machine has asked it and holds two publishes of it, because until then nothing says how long a publish lives. `due_by` is the last check plus the larger of half the shortest time a publish has lately lived and the feed's own next check with two heartbeats to spare. A wait the source asked for is passed on as `not_before`, and the Worker honours it.

## The heartbeat

```json
{
  "version": 1,
  "written": "2026-12-02T12:00:00Z",
  "user_agent": "riffle/<version> (+https://github.com/riffletcg/riffle)",
  "feeds": [
    {
      "source": "cardkingdom",
      "feed": "pricelist",
      "url": "https://...",
      "accept": "application/json",
      "hosts": ["..."],
      "checked": "2026-12-02T11:55:00Z",
      "not_before": null,
      "due_by": "2026-12-02T23:55:00Z",
      "every_seconds": 43200,
      "via": null
    }
  ]
}
```

The Worker sends the same `User-Agent`, `Accept`, and `Accept-Encoding` the collecting machine does, asks only an `https` address on a host in `hosts`, and does not follow a source that sends it elsewhere.

## What the Worker keeps

Nothing in the Worker's bucket is ever written twice, so each try of a slot has objects of its own. A slot is named by its first moment and a try by the tick of the timer it was made on, both written as `20261202T120000Z`. A feed's name is percent-encoded.

```text
captures/<source>/<feed>/<slot>/<try>/body            the body as it came
captures/<source>/<feed>/<slot>/<try>/exchange.json   the exchange; written last
misses/<source>/<feed>/<slot>/<try>.json              a try that kept nothing
```

`exchange.json` holds the request (method, address, headers), the status, the response headers, when the asking started and finished, and how many bytes the body is. A body with no `exchange.json` beside it is a try that was cut short. A miss holds the status or the reason, and `retry_at`: a failed feed waits five minutes, then ten, then twenty, never more than half its slot, and never less than a `Retry-After` the source sent.

## Once, on Cloudflare

These commands need your Cloudflare account. Run them from `workers/` after `pnpm install`.

1. Make the two buckets. The heartbeat has a bucket of its own because an R2 token is scoped to a bucket, and the collecting machine must be able to write the heartbeat and nothing else.

```sh
pnpm exec wrangler r2 bucket create riffle-heartbeat
pnpm exec wrangler r2 bucket create riffle-second-capture
```

2. Lock the Worker's bucket, so nothing in it can be overwritten or deleted for ninety days, and have the bucket remove what is older than that itself. The collecting machine normally brings an object home the night after it is written, and tells you when one has waited two days.

```sh
pnpm exec wrangler r2 bucket lock add riffle-second-capture kept "" --retention-days 90
pnpm exec wrangler r2 bucket lifecycle add riffle-second-capture old "" --expire-days 91 --abort-multipart-days 1
```

3. Deploy the Worker.

```sh
pnpm exec wrangler deploy -c second-capture/wrangler.jsonc
```

4. Make two R2 API tokens for the collecting machine: one that may read and write objects in `riffle-heartbeat` only, and one that may only read objects in `riffle-second-capture`. The collecting machine holds no token that can write or delete in the Worker's bucket.

## Once, on the collecting machine

1. Write an rclone configuration for each token. Both name their remote `r2`.

`/etc/riffle/credentials/rclone-heartbeat.conf`, with the first token, and `/etc/riffle/credentials/rclone-reconcile.conf`, with the second:

```ini
[r2]
type = s3
provider = Cloudflare
access_key_id = <the token's access key id>
secret_access_key = <the token's secret access key>
endpoint = https://<account id>.r2.cloudflarestorage.com
```

2. Name the remotes in the settings.

```toml
[jobs]
rclone_config = "$CREDENTIALS_DIRECTORY/rclone.conf"
heartbeat_remote = "r2:riffle-heartbeat/heartbeat.json"
second_capture_remote = "r2:riffle-second-capture"
```

The shipped job table hands the `heartbeat` job the first file and the `reconcile` job the second, each under the name `rclone.conf`.

3. Install the timers ([Install the timers](install-the-timers.md)), and see the heartbeat go.

```sh
riffle jobs heartbeat
```

It writes `jobs/heartbeat.json` in the data directory and copies it to the remote. It exits 3 when the collectors' newest attempt is too old for them to be asking, so the job's check on the hosted monitor fails when collecting has stopped.

## Bring the captures home

The `reconcile` job runs `riffle captures reconcile` at 02:00 UTC. It copies from the bucket what it has not dealt with yet, and for each slot the Worker acted on, one of five things is true:

| Outcome | What it means | What is written |
|---|---|---|
| this machine's only | the Worker failed, and this machine asked the feed in the slot all the same | nothing |
| imported | only the Worker has the feed for the slot | its capture, by `worker` |
| the same | both have it, with the same content after decoding | nothing |
| differ | both have it, and the content differs | the Worker's capture as well, and you are told |
| lost | neither has it | an attempt line that says so, and you are told |

It also tells you when something has waited in the bucket more than two days. When there is anything to tell, the command exits 3, the job fails, and the failure notice names it. Nothing in the bucket is changed: the collecting machine keeps the names of what it has dealt with under `second/reconciled` in the data directory and leaves those out of the next copy.

Cloudflare may take a content encoding off a body before the Worker sees it. The collecting machine notices that a body does not begin as its headers say it is encoded, keeps the body as it is, and sets the headers that described it as served aside under `X-Archive-Orig-` names.

To read a folder that already holds the bucket's objects, with no remote:

```sh
riffle captures reconcile --from /path/to/folder
```

## Check the Workers

```sh
pnpm install
pnpm run lint
pnpm run check
pnpm run test
```

The tests run each Worker in Cloudflare's local runtime with its bindings from its own `wrangler.jsonc` held in memory, and answer every request it sends out themselves. Nothing is deployed and no network is used.

## Measure the plan's limits

Whether a file of several hundred megabytes passes through the Worker within the free plan's limit on processor time can only be measured on Cloudflare. `second-capture/proof/measure.ts` measures one real run. It has not been run yet, and the answer decides whether the Worker stays on the free plan.

It uses a Worker and two buckets of its own, so it touches nothing real. Run from `workers/`:

```sh
pnpm exec wrangler r2 bucket create riffle-heartbeat-proof
pnpm exec wrangler r2 bucket create riffle-second-capture-proof
pnpm exec wrangler deploy -c second-capture/wrangler.jsonc --env proof
node second-capture/proof/measure.ts "$RIFFLE_DATA/jobs/heartbeat.json" scryfall bulk/default_cards
```

The script takes a heartbeat the collecting machine wrote, marks the one feed you name as missed a minute ago, puts that in the proof's heartbeat bucket, and watches the proof Worker's next run. It prints the run's outcome, its processor time and elapsed time where Cloudflare reports them, and what the Worker said it kept. Then it writes a heartbeat with no feeds, so the Worker asks nothing more. The file passes when the outcome is `ok` and the bytes kept are the bytes the source serves. This asks the source once from Cloudflare, so choose a feed whose source allows that.

When you are done, delete the proof Worker, empty its buckets, and delete them.

## The prober

`workers/prober/` is a second Worker on a five-minute timer. It asks the service's health address from outside the service and, when the answer is a good one, asks the address of its own check on the hosted monitor. It says nothing otherwise, so the monitor raises the alarm when the service is down, when the prober cannot reach it, and when the prober itself stops.

There is no service yet, so the prober is not deployed and asks nothing until both of its addresses are set:

- `HEALTH_URL`, a variable in `prober/wrangler.jsonc`: the service's health address.
- `CHECK_URL`, a secret, set with `pnpm exec wrangler secret put CHECK_URL -c prober/wrangler.jsonc`: the check's address.

A good answer is any `2xx` status within ten seconds. What the health address must check before it answers well is the service's to decide.
