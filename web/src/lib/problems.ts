/**
 * Refusals and failures, as the service and the rules engine name them and as
 * the site words them.
 *
 * The service answers a refused request with a problem document: a stable
 * code and the values that code's message takes. The site shows its own words
 * for the code, from the language files, and never the document's own prose.
 */
import type {MessageKey, Values} from './i18n.ts';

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

// The codes the site has words for. Any other is worded as a failure.
const worded: readonly MessageKey[] = [
  'problem.accounts.email_invalid',
  'problem.accounts.link_invalid',
  'problem.accounts.link_elsewhere',
  'problem.accounts.too_young',
  'problem.accounts.passkey_refused',
  'problem.accounts.passkey_unusable',
  'problem.accounts.passkey_exists',
  'problem.accounts.ceremony_invalid',
  'problem.request.rate_limited',
  'problem.request.reauthentication_required',
  'problem.request.sign_in_required',
  'problem.request.failed',
  'problem.request.not_found',
  'problem.request.scope_required',
  'problem.sync.erased',
  'problem.sync.not_readable',
  'problem.sync.row_malformed',
  'problem.sync.change_malformed',
  'problem.sync.entity_unknown',
  'problem.lists.group_unknown',
  'problem.lists.text_refused',
  'problem.accounts.purpose_unknown',
  'problem.collection.unbalanced',
  'problem.site.age_invalid',
  'problem.site.passkey_cancelled',
  'problem.site.no_passphrase',
  'problem.site.replay_differs',
  'problem.site.not_a_game',
  'problem.site.cards_need_scripts',
  'problem.site.share_unchosen',
  'problem.events.registration_closed',
  'problem.events.list_unreadable',
  'problem.events.name_malformed',
  'problem.events.kind_unknown',
  'problem.events.cannot_start',
  'problem.events.not_running',
  'problem.events.round_unfinished',
  'problem.events.result_invalid',
  'problem.events.list_malformed',
  'problem.trading.trade_malformed',
  'problem.trading.line_malformed',
  'problem.trading.answer_unknown',
  'problem.trading.answered',
  'problem.engine.release_mismatch',
  'problem.engine.run_refused',
  'problem.engine.no_behaviour',
  'problem.engine.action_invalid',
  'problem.engine.game_over',
  'problem.engine.state_invalid',
  'problem.engine.setup_invalid',
  'problem.engine.behaviour_invalid',
  'problem.engine.seed_invalid',
  'problem.engine.definition_invalid',
  'problem.run.coverage_below',
  'problem.run.items_without_behaviour',
  'problem.run.release_mismatch',
  'problem.run.catalog_mismatch',
  'problem.run.list_invalid',
  'problem.run.item_unknown',
  'problem.run.input_missing',
  'problem.run.policy_unknown',
  'problem.run.behaviours_invalid',
  'problem.run.language_unsupported',
  'problem.run.recipe_undealable',
  'problem.definition.games_invalid',
  'problem.definition.turns_invalid',
  'problem.definition.seed_too_large',
  'problem.definition.version_unsupported',
  'problem.definition.unreadable',
];

/** Returns the message that words a problem, and the values the message takes. */
export function problemWords(problem: Problem): {
  id: MessageKey;
  values: Values;
} {
  const id = worded.find(key => key === `problem.${problem.code}`);
  if (!id) {
    return problemWords(failed);
  }
  const values: Values = {};
  for (const [name, value] of Object.entries(problem.params)) {
    if (typeof value === 'string' || typeof value === 'number') {
      values[name] = value;
    }
  }
  // A wait is given in seconds, and is said in whole minutes.
  const seconds = Number(problem.params.retry_after) || 0;
  return {
    id,
    values: {...values, minutes: Math.max(1, Math.ceil(seconds / 60))},
  };
}
