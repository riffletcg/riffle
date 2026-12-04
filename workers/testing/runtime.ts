/**
 * Runs a Worker of this folder as Cloudflare would, on this machine: its code
 * bundled, its bindings read from its own wrangler.jsonc and held in memory,
 * and every request it sends out answered by the test instead of the network.
 */

import {fileURLToPath} from 'node:url';

import {build} from 'esbuild';
import {
  convertV4MiniflareOptions,
  Miniflare,
  type Request,
  type Response,
} from 'miniflare';
import {unstable_getMiniflareWorkerOptions} from 'wrangler';

const HERE = fileURLToPath(new URL('..', import.meta.url));

/** Answers a request the Worker sends out. */
export type Outside = (request: Request) => Response | Promise<Response>;

/**
 * Start a Worker.
 *
 * @param name The Worker's folder.
 * @param outside What answers the requests it sends out.
 * @param bindings Variables and secrets to add to those its config names.
 */
export async function start(
  name: string,
  outside: Outside,
  bindings: Record<string, string | number> = {},
): Promise<Miniflare> {
  const bundled = await build({
    entryPoints: [`${HERE}${name}/src/index.ts`],
    bundle: true,
    format: 'esm',
    target: 'es2024',
    write: false,
  });
  const config = unstable_getMiniflareWorkerOptions(
    `${HERE}${name}/wrangler.jsonc`,
  ).workerOptions;
  // The bundle is one module, so the rules for finding others are left out.
  delete config.modulesRules;
  // Wrangler describes a Worker in the form Miniflare took before this one.
  return new Miniflare(
    convertV4MiniflareOptions({
      ...config,
      modules: true,
      script: bundled.outputFiles[0].text,
      bindings: Object.assign({}, config.bindings, bindings),
      outboundService: outside,
    }),
  );
}
