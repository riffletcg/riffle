/**
 * Measures one real run of the second capture on Cloudflare: whether a feed's
 * file passes from its source into the bucket within the plan's limits, and
 * how much processor time and how long the run took.
 *
 * It needs an account, so it is run by a person, after the proof's own Worker
 * and buckets are made (docs/how-to/set-up-the-second-capture.md). It writes a
 * heartbeat that says one feed was missed, watches the proof Worker's next
 * run, prints what the run came to, and then writes a heartbeat with no feeds
 * so the Worker asks nothing more. It touches only the proof's buckets.
 *
 *   node second-capture/proof/measure.ts <heartbeat.json> <source> <feed>
 *
 * The heartbeat is the file `riffle jobs heartbeat` writes on the machine that
 * collects, at `<data directory>/jobs/heartbeat.json`.
 */

import {spawn, spawnSync} from 'node:child_process';
import {mkdtempSync, readFileSync, writeFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';

const WORKER = 'riffle-second-capture-proof';
const HEARTBEAT = 'riffle-heartbeat-proof/heartbeat.json';
/** Two of the Worker's ticks: the run to watch is one of the next two. */
const PATIENCE = 11 * 60_000;

/**
 * Split text into the JSON objects that follow one another in it, and return
 * them with whatever is left over, which is the start of the next.
 */
export function objects(text: string): [unknown[], string] {
  const found: unknown[] = [];
  let depth = 0;
  let quoted = false;
  let start = 0;
  for (let at = 0; at < text.length; at++) {
    const c = text[at];
    if (quoted) {
      at += c === '\\' ? 1 : 0;
      quoted = c !== '"';
    } else if (c === '"') {
      quoted = true;
    } else if (c === '{') {
      start = depth++ === 0 ? at : start;
    } else if (c === '}' && --depth === 0) {
      found.push(JSON.parse(text.slice(start, at + 1)));
      start = at + 1;
    }
  }
  return [found, text.slice(start)];
}

function say(step: string): void {
  console.log(`\n== ${step}`);
}

function wrangler(...words: string[]): void {
  console.log(`   wrangler ${words.join(' ')}`);
  const run = spawnSync('pnpm', ['exec', 'wrangler', ...words], {
    stdio: 'inherit',
  });
  if (run.status !== 0) {
    throw new Error(`wrangler ${words[0]} ended with ${run.status}`);
  }
}

function put(folder: string, heartbeat: object): void {
  const file = join(folder, 'heartbeat.json');
  writeFileSync(file, JSON.stringify(heartbeat));
  wrangler('r2', 'object', 'put', HEARTBEAT, '--file', file, '--remote');
}

interface Run {
  outcome: string;
  cpuTime?: number;
  wallTime?: number;
  event?: {cron?: string};
  logs: {message: unknown[]}[];
}

/** Watch the proof Worker until a timed run says what it did with the feed. */
function watched(source: string, feed: string): Promise<Run> {
  return new Promise((resolve, reject) => {
    const tail = spawn(
      'pnpm',
      ['exec', 'wrangler', 'tail', WORKER, '--format', 'json'],
      {stdio: ['ignore', 'pipe', 'inherit']},
    );
    const timer = setTimeout(() => {
      tail.kill();
      reject(new Error('no run of the Worker was seen in eleven minutes'));
    }, PATIENCE);
    let rest = '';
    tail.stdout.on('data', (chunk: Buffer) => {
      const [runs, left] = objects(rest + chunk.toString());
      rest = left;
      for (const run of runs as Run[]) {
        const said = run.logs?.map(log => log.message.join(' ')).join('\n');
        const about = said?.includes(`"source":"${source}","feed":"${feed}"`);
        if (run.event?.cron === undefined) {
          continue;
        }
        console.log(`   a run ended ${run.outcome}`);
        if (about || run.outcome !== 'ok') {
          clearTimeout(timer);
          tail.kill();
          resolve(run);
        }
      }
    });
  });
}

async function main(file: string, source: string, feed: string) {
  const held = JSON.parse(readFileSync(file, 'utf8'));
  const stands = held.feeds.find(
    (one: {source: string; feed: string}) =>
      one.source === source && one.feed === feed,
  );
  if (stands === undefined) {
    throw new Error(`${file} has no feed ${feed} of ${source}`);
  }
  const folder = mkdtempSync(join(tmpdir(), 'second-capture-proof-'));
  const missed = new Date(Date.now() - 60_000).toISOString();

  say(
    `Writing a heartbeat that says ${source} ${feed} was missed a minute ago`,
  );
  put(folder, {
    ...held,
    feeds: [{...stands, due_by: missed, not_before: null}],
  });

  say("Watching the proof Worker's next timed run (up to eleven minutes)");
  let run: Run | null = null;
  try {
    run = await watched(source, feed);
  } finally {
    say('Writing a heartbeat with no feeds, so the Worker asks nothing more');
    put(folder, {...held, feeds: []});
  }

  say('What the run came to');
  console.log(`   outcome:        ${run.outcome}`);
  console.log(`   processor time: ${run.cpuTime ?? 'not reported'} ms`);
  console.log(`   elapsed time:   ${run.wallTime ?? 'not reported'} ms`);
  for (const log of run.logs) {
    console.log(`   it said:        ${log.message.join(' ')}`);
  }
  console.log(
    '\nThe file passes within the plan when the outcome is "ok" and the line' +
      ' the Worker\nsaid has "kept" with the number of bytes the source' +
      ' serves. An outcome of\n"exceededCpu" or "exceededMemory" is the' +
      ' plan refusing it.',
  );
}

if (import.meta.main) {
  const [file, source, feed] = process.argv.slice(2);
  if (feed === undefined) {
    console.error(
      'usage: node second-capture/proof/measure.ts <heartbeat.json> <source> <feed>',
    );
    process.exitCode = 2;
  } else {
    await main(file, source, feed);
  }
}
