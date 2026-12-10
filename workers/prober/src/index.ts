/**
 * The prober: asks the service's health address from outside the service,
 * and tells the hosted monitor each time the answer is good. The monitor
 * raises the alarm when the telling stops, so a prober that cannot reach the
 * service, or cannot run at all, raises it by saying nothing.
 */

import {why} from '../../shared/src/why.ts';

export interface Env {
  /** The service's health address. */
  HEALTH_URL: string;
  /** The address of this prober's check on the hosted monitor. A secret. */
  CHECK_URL?: string;
  /** How long the service, and then the monitor, is given to answer. */
  ANSWER_SECONDS: number;
}

/**
 * Who is asking, and where to reach whoever runs it. The service refuses a
 * request that does not name its client and what it accepts.
 */
const AGENT = 'riffle-prober (+https://github.com/riffletcg/riffle)';

/** Ask an address, and return why its answer is not a good one; '' when it is. */
async function wrong(
  url: string,
  accept: string,
  seconds: number,
): Promise<string> {
  try {
    const answer = await fetch(url, {
      headers: {Accept: accept, 'User-Agent': AGENT},
      redirect: 'manual',
      signal: AbortSignal.timeout(seconds * 1000),
    });
    await answer.body?.cancel();
    return answer.ok ? '' : `HTTP ${answer.status}`;
  } catch (e) {
    return `no answer (${why(e)})`;
  }
}

export default {
  async scheduled(_controller, env): Promise<void> {
    if (!env.CHECK_URL) {
      console.log('no check is set, so nothing is asked');
      return;
    }
    const unwell = await wrong(
      env.HEALTH_URL,
      'application/json',
      env.ANSWER_SECONDS,
    );
    if (unwell) {
      console.log(`the service is not well: ${unwell}`);
      return;
    }
    // The check's address is a secret, so what went wrong is said without it.
    const untold = await wrong(env.CHECK_URL, '*/*', env.ANSWER_SECONDS);
    if (untold) {
      throw new Error(
        `the monitor was not told the service is well: ${untold}`,
      );
    }
  },
} satisfies ExportedHandler<Env>;
