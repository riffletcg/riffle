/**
 * Calls by name to a dedicated worker, which keeps a WebAssembly module off
 * the page so the page stays responsive while it works.
 *
 * The page sends the name of a function and its arguments, with a number for
 * the call, and the worker answers with that number and what the function
 * returned, or the error it threw.
 */

/** Calls a function by its name, with its arguments, and answers with its result. */
export type Call = (name: string, args: unknown[]) => Promise<unknown>;

/** Sends each call to a worker, and answers with what the worker answers. */
export function sendTo(worker: Worker): Call {
  const waiting = new Map<
    number,
    {resolve: (result: unknown) => void; reject: (error: Error) => void}
  >();
  let last = 0;
  worker.onmessage = ({data}: MessageEvent) => {
    const call = waiting.get(data.id)!;
    waiting.delete(data.id);
    if ('error' in data) {
      call.reject(new Error(data.error));
    } else {
      call.resolve(data.result);
    }
  };
  worker.onerror = event => {
    for (const call of waiting.values()) {
      call.reject(new Error(event.message));
    }
    waiting.clear();
  };
  return (name, args) =>
    new Promise((resolve, reject) => {
      waiting.set(++last, {resolve, reject});
      worker.postMessage({id: last, name, args});
    });
}

/** Answers, inside a worker, each call the page sends. */
export function answerCalls(call: Call) {
  addEventListener(
    'message',
    async ({
      data,
    }: MessageEvent<{id: number; name: string; args: unknown[]}>) => {
      try {
        postMessage({id: data.id, result: await call(data.name, data.args)});
      } catch (error) {
        postMessage({id: data.id, error: String(error)});
      }
    },
  );
}
