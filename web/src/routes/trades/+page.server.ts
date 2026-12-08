import {fail} from '@sveltejs/kit';
import {release} from '#lib/server/release.ts';
import {signedInAs} from '#lib/server/account.ts';
import {namesOf} from '#lib/server/people.ts';
import {
  act,
  answered,
  ask,
  every,
  type Caller,
  type GroupView,
} from '#lib/server/service.ts';
import type {TradeLine, TradeView} from '#lib/trades.ts';
import type {Actions, PageServerLoadEvent} from './$types';

/** Everyone the reader shares a group with, whom they may offer a trade. */
async function members(caller: Caller, me: string) {
  const groups = answered(
    await ask<GroupView[]>(caller, '/playgroups', {area: 'social'}),
  );
  const read = await Promise.all(
    groups.map(group =>
      ask<GroupView>(caller, `/playgroups/${group.group_id}`, {
        area: 'social',
      }),
    ),
  );
  const ids = read.flatMap(
    group => answered(group).members?.map(member => member.user_id) ?? [],
  );
  return [...new Set(ids)].filter(id => id !== me).sort();
}

/**
 * Reads the trades the reader offered or was offered, newest first, whom
 * they may offer one, their names, and the search release the page matches
 * cards with.
 */
export async function load(event: PageServerLoadEvent) {
  const me = await signedInAs(event);
  if (!me) {
    return {me: undefined};
  }
  const [trades, partners, search] = await Promise.all([
    every<TradeView>(event, '/trades', 'trading'),
    members(event, me.user_id),
    release('search'),
  ]);
  const offered = answered(trades);
  const names = await namesOf(event, [
    ...partners,
    ...offered.flatMap(trade => [trade.proposer_id, trade.counterparty_id]),
  ]);
  return {
    me: me.user_id,
    trades: offered,
    partners,
    names,
    search: search?.version,
  };
}

/** A side's money, as a line, when the form gives an amount. */
function cash(form: FormData, side: TradeLine['side']): TradeLine[] {
  const amount = String(form.get(`${side}-cash`) ?? '').trim();
  const currency = String(form.get(`${side}-currency`) ?? '').trim();
  return amount
    ? [{side, cash_amount: amount, currency: currency.toUpperCase()}]
    : [];
}

/** The printings a form names, as the page matched them on the device. */
function printings(form: FormData): TradeLine[] | undefined {
  try {
    const lines = JSON.parse(String(form.get('printings') || '[]'));
    return Array.isArray(lines) ? lines : undefined;
  } catch {
    return undefined;
  }
}

export const actions = {
  /** Offers a trade to someone the reader shares a group with. */
  offer: async event => {
    const form = await event.request.formData();
    const given = printings(form);
    if (!given) {
      return fail(422, {problem: {code: 'trading.line_malformed', params: {}}});
    }
    // Cards are matched to printings on the device, which a page with no script cannot do.
    const cards = ['proposer-cards', 'counterparty-cards'].some(name =>
      String(form.get(name) ?? '').trim(),
    );
    if (cards && !given.length) {
      return fail(422, {
        problem: {code: 'site.cards_need_scripts', params: {}},
      });
    }
    const {refused} = await act(event, '/trades', {
      method: 'POST',
      area: 'trading',
      body: {
        counterparty_id: String(form.get('counterparty') ?? ''),
        note: String(form.get('note') ?? ''),
        lines: [
          ...given,
          ...cash(form, 'proposer'),
          ...cash(form, 'counterparty'),
        ],
      },
    });
    return refused ?? {offered: true};
  },

  /** Accepts or declines a trade offered to the reader, or withdraws one they offered. */
  answer: async event => {
    const form = await event.request.formData();
    const trade = encodeURIComponent(String(form.get('trade') ?? ''));
    const {refused} = await act(event, `/trades/${trade}/state`, {
      method: 'PUT',
      area: 'trading',
      body: {state: String(form.get('state') ?? '')},
    });
    return refused;
  },
} satisfies Actions;
