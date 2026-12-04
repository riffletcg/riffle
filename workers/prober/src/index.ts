/**
 * The prober: asks the service's health address from outside the service,
 * and tells the hosted monitor each time the answer is good. The monitor
 * raises the alarm when the telling stops, so a prober that cannot reach the
 * service, or cannot run at all, raises it by saying nothing.
 */

export interface Env {
  /** The service's health address. Unset until there is a service to ask. */
  HEALTH_URL?: string;
  /** The address of this prober's check on the hosted monitor. A secret. */
  CHECK_URL?: string;
  /** How long the service, and then the monitor, is given to answer. */
  ANSWER_SECONDS: number;
}

/** Ask an address, and return why its answer is not a good one; '' when it is. */
async function wrong(url: string, seconds: number): Promise<string> {
  try {
    const answer = await fetch(url, {
      redirect: 'manual',
      signal: AbortSignal.timeout(seconds * 1000),
    });
    await answer.body?.cancel();
    return answer.ok ? '' : `HTTP ${answer.status}`;
  } catch (e) {
    return `no answer (${e instanceof Error ? e.message : e})`;
  }
}

export default {
  async scheduled(_controller, env): Promise<void> {
    if (!env.HEALTH_URL || !env.CHECK_URL) {
      console.log('no health address or no check is set, so nothing is asked');
      return;
    }
    const unwell = await wrong(env.HEALTH_URL, env.ANSWER_SECONDS);
    if (unwell) {
      console.log(`the service is not well: ${unwell}`);
      return;
    }
    // The check's address is a secret, so what went wrong is said without it.
    const untold = await wrong(env.CHECK_URL, env.ANSWER_SECONDS);
    if (untold) {
      throw new Error(
        `the monitor was not told the service is well: ${untold}`,
      );
    }
  },
} satisfies ExportedHandler<Env>;
