/**
 * The rules engine in a dedicated worker, as the playtest page calls it: each
 * function by its name, with the arguments its binding declares, answered
 * with the record that function gives.
 */
import type {Functions} from '../engine.ts';
import {sendTo} from '../worker.ts';
import {
  given,
  type Answer,
  type Coverage,
  type Decided,
  type Observation,
  type Ran,
  type State,
  type Versions,
} from './types.ts';

/** What each of the engine's functions answers with. */
interface Answers {
  coverage: Coverage;
  reset: Observation;
  run: Ran;
  step: Observation;
  version: Versions;
}

/** The engine in a dedicated worker, as the page calls it. */
export interface Engine {
  /** Calls one of the engine's functions and reads its answer. */
  ask: <K extends keyof Functions>(
    name: K,
    ...args: Parameters<Functions[K]>
  ) => Promise<Answer<Answers[K]>>;
  /** Stops the worker, and with it anything it was working on. */
  stop: () => void;
}

/**
 * Makes an engine that starts its worker at the first call, so a page that
 * is only read never downloads the engine.
 */
export function startEngine(): Engine {
  let worker: Worker | undefined;
  let call: ReturnType<typeof sendTo> | undefined;
  return {
    ask: async (name, ...args) => {
      worker ??= new Worker(new URL('../engine.worker.ts', import.meta.url), {
        type: 'module',
      });
      call ??= sendTo(worker);
      return JSON.parse((await call(name, args)) as string);
    },
    stop: () => {
      worker?.terminate();
      worker = call = undefined;
    },
  };
}

/** The person's decision to take the option at a place, as the page words it. */
export function decision(observed: Observation, place: number): Decided {
  return {
    asked: observed.asking!.asked,
    chosen: observed.asking!.options[place],
    place,
    turn: observed.view.turn,
    step: observed.view.step,
  };
}

/**
 * Plays a saved game again from its seed, giving the person's choices in the
 * order its log holds them. The policies' choices are made again by the
 * engine, which makes them alike, so the replay ends where the game was
 * saved; a log that does not replay so is refused.
 */
export async function replay(
  saved: State,
  ask: Engine['ask'],
): Promise<Answer<{observed: Observation; decided: Decided[]}>> {
  let observed = await ask('reset', saved.seed, JSON.stringify(saved.table));
  const decided: Decided[] = [];
  while (
    given(observed, 'state') &&
    !observed.over &&
    observed.state.log.length < saved.log.length
  ) {
    const action = saved.log[observed.state.log.length];
    if (observed.asking?.options[action]) {
      decided.push(decision(observed, action));
    }
    observed = await ask('step', JSON.stringify(observed.state), action);
  }
  if (!given(observed, 'state')) {
    return observed;
  }
  const same =
    observed.state.log.length === saved.log.length &&
    observed.state.log.every((place, at) => place === saved.log[at]);
  return same
    ? {observed, decided, problems: []}
    : {problems: [{code: 'site.replay_differs', params: {}}]};
}

/** Reads a file this page downloaded as a saved game, or nothing when it holds none. */
export function savedGame(text: string): State | undefined {
  try {
    const saved = JSON.parse(text) as Partial<State> | null;
    return saved?.table && Array.isArray(saved.log)
      ? (saved as State)
      : undefined;
  } catch {
    return undefined;
  }
}
