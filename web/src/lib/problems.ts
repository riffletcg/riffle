/**
 * Refusals and failures, as the service and the rules engine name them and as
 * the site words them.
 *
 * The service answers a refused request with a problem document: a stable
 * code and the values that code's message takes. The site shows its own words
 * for the code, from the language files, and never the document's own prose.
 */
import type {MessageKey, Messages, Values} from './i18n.ts';

export interface Problem {
  /** The stable code, such as `accounts.link_invalid`. */
  code: string;
  /** The values the code's message is filled with. */
  params: Record<string, unknown>;
  /** What the core found wrong with what was sent, when the core judged it. */
  errors?: Array<{code: string; params?: Record<string, unknown>}>;
}

/** What is shown when the service gave no reason, or could not be reached. */
export const failed: Problem = {code: 'request.failed', params: {}};

/** Makes the short reference an unexpected error is logged and shown with. */
export const errorReference = () => crypto.randomUUID().slice(0, 8);

/**
 * Answers with a problem document, as the service does: the code and its
 * values for the reader's own words, and a title in English for a person
 * reading a log.
 */
export function problemResponse(
  status: number,
  {code, params}: Problem,
  title: string,
  headers: Record<string, string> = {},
): Response {
  return Response.json(
    {type: `urn:riffle:problem:${code}`, title, status, code, params},
    {
      status,
      headers: {
        'Content-Type': 'application/problem+json',
        'Cache-Control': 'no-store',
        ...headers,
      },
    },
  );
}

/** Reads the problem a refused request was answered with. */
export async function readProblem(response: Response): Promise<Problem> {
  const type = response.headers.get('content-type') ?? '';
  if (type.startsWith('application/problem+json')) {
    const document = await response.json().catch(() => null);
    if (typeof document?.code === 'string') {
      return {
        code: document.code,
        params: document.params ?? {},
        ...(Array.isArray(document.errors) ? {errors: document.errors} : {}),
      };
    }
  }
  return failed;
}

/**
 * Returns the message that words a problem, and the values the message
 * takes. A code the language has no words for is worded as a failure.
 */
export function problemWords(
  problem: Problem,
  messages: Pick<Messages, 'has'>,
): {
  id: MessageKey;
  values: Values;
} {
  const id = `problem.${problem.code}`;
  if (!messages.has(id)) {
    return problemWords(failed, messages);
  }
  const values: Values = {};
  for (const [name, value] of Object.entries(problem.params)) {
    if (typeof value === 'string' || typeof value === 'number') {
      values[name] = value;
    }
  }
  // A retired part's sunset is given as a timestamp, and is said as a date.
  if (typeof problem.params.sunset === 'string') {
    values.sunset = new Date(problem.params.sunset);
  }
  // A wait is given in seconds, and is said in whole minutes.
  const seconds = Number(problem.params.retry_after) || 0;
  return {
    id,
    values: {...values, minutes: Math.max(1, Math.ceil(seconds / 60))},
  };
}
