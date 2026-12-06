/**
 * The second capture: a collector on another network, for the feeds that
 * cannot be asked again. It asks a feed only when the collector at home has
 * missed it, and keeps what it gets in a bucket of its own.
 */

import {type Env, tick} from './capture.ts';

export default {
  async scheduled(controller, env): Promise<void> {
    await tick(env, new Date(controller.scheduledTime));
  },
} satisfies ExportedHandler<Env>;
