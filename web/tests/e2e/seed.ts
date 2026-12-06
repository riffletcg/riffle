/**
 * Puts the made-up datasets in the bucket of a local Worker's state, so the
 * pages built from releases have something to read.
 *
 * Run as `node tests/e2e/seed.ts <folder>`, with the folder the Worker keeps
 * its state in.
 */
import {execFileSync} from 'node:child_process';
import {mkdirSync, writeFileSync} from 'node:fs';
import {bucketObjects} from '../fixtures/release.ts';

const state = process.argv[2];
const files = `${state}/fixture`;
mkdirSync(files, {recursive: true});
const listed = [...bucketObjects()].map(([key, body], at) => {
  const file = `${files}/${at}`;
  writeFileSync(file, body);
  return {key, file};
});
writeFileSync(`${files}/objects.json`, JSON.stringify(listed));
console.log(`Putting ${listed.length} objects in the bucket kept in ${state}.`);
execFileSync(
  'node_modules/.bin/wrangler',
  [
    'r2',
    'bulk',
    'put',
    'riffle-data',
    '--local',
    '--persist-to',
    state,
    '--filename',
    `${files}/objects.json`,
  ],
  {stdio: 'inherit'},
);
