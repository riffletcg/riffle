import {describe, expect, it} from 'vitest';
import {
  appointable,
  cutQuestion,
  cutRuns,
  recorded,
  reportable,
  seatOf,
  type GroupEvent,
  type RoundTable,
} from '#lib/events.ts';
import {core} from '../fixtures/core.ts';

const table = (
  table_no: number,
  first_id: string,
  second_id: string | null,
  first_wins: number | null = null,
): RoundTable => ({
  round: 1,
  table_no,
  first_id,
  second_id,
  first_wins,
  second_wins: first_wins === null ? null : 0,
  draws: first_wins === null ? null : 0,
});

const round = [
  table(1, 'ann', 'bob', 2),
  table(2, 'cat', 'dan'),
  table(3, 'eve', null),
];

describe('an event’s round', () => {
  it('counts a result as recorded once the first player’s games are, a win of none included', () => {
    expect(round.map(recorded)).toEqual([true, false, false]);
    expect(recorded(table(4, 'fay', 'gus', 0))).toBe(true);
  });

  it('finds the table where a player sits, and none for someone not playing', () => {
    expect(seatOf(round, 'bob')?.table_no).toBe(1);
    expect(seatOf(round, 'eve')?.table_no).toBe(3);
    expect(seatOf(round, 'zed')).toBeUndefined();
  });

  it('lets a player record their own table, and the organiser every table but a bye', () => {
    expect(reportable(round, 'dan', false).map(each => each.table_no)).toEqual([
      2,
    ]);
    expect(reportable(round, 'eve', false)).toEqual([]);
    expect(reportable(round, 'org', true).map(each => each.table_no)).toEqual([
      1, 2,
    ]);
  });
});

describe('appointing judges', () => {
  it('offers every member but the organiser and those who judge already', () => {
    const judges = [{user_id: 'bob', appointed_at: '2026-12-07T18:00:00Z'}];
    expect(appointable(['org', 'ann', 'bob', 'cat'], judges, 'org')).toEqual([
      'ann',
      'cat',
    ]);
  });
});

describe('the question of making the top cut', () => {
  const held = {
    event_id: '0123abcd-4567-89ef-0123-456789abcdef',
    game_id: 'mtg',
    swiss_rounds: 3,
    top_cut: 2,
  } as GroupEvent;
  const scoring = core.scoring('mtg').scoring;
  const standings = ['ann', 'cat', 'eve', 'bob', 'dan'].map((user_id, at) => ({
    user_id,
    place: at + 1,
    tiebreakers: [],
    points: 0,
    wins: 0,
    losses: 0,
    draws: 0,
  }));

  it('counts the round in progress among the rounds left, and seeds the runs by the event', () => {
    const asked = cutQuestion(held, scoring, [round], standings, 'dan', 0)!;
    expect(asked.players).toEqual(['ann', 'cat', 'eve', 'bob', 'dan']);
    expect(asked.tables).toEqual([
      {
        first: 'ann',
        second: 'bob',
        first_wins: 2,
        second_wins: 0,
        drawn_games: 0,
      },
      {first: 'cat', second: 'dan'},
      {first: 'eve'},
    ]);
    expect(asked.projection).toEqual({
      scoring,
      rounds: 3,
      cut: 2,
      player: 'dan',
      runs: cutRuns,
      seed: 0x0123abcd,
    });
  });

  it('leaves out a round once every table of it has a result, and asks for no reader who does not play', () => {
    const finished = round.map(each => ({
      ...each,
      first_wins: 1,
      second_wins: 0,
    }));
    const asked = cutQuestion(held, scoring, [finished], standings, 'org', 0)!;
    expect(asked.projection.rounds).toBe(2);
    expect(asked.projection.player).toBeUndefined();
  });

  it('is not asked until both the rounds and the cut are planned and a round is paired', () => {
    expect(
      cutQuestion(
        {...held, swiss_rounds: null},
        scoring,
        [round],
        standings,
        'dan',
        0,
      ),
    ).toBeUndefined();
    expect(
      cutQuestion(
        {...held, top_cut: null},
        scoring,
        [round],
        standings,
        'dan',
        0,
      ),
    ).toBeUndefined();
    expect(cutQuestion(held, scoring, [], [], 'dan', 0)).toBeUndefined();
  });

  it('is not asked for a game the core has no scoring for', () => {
    expect(
      cutQuestion(held, undefined, [round], standings, 'dan', 0),
    ).toBeUndefined();
  });

  it('takes even odds as a win as likely as a loss, with the share drawn the game’s results show', () => {
    expect(
      cutQuestion(held, scoring, [round], standings, 'dan', 0)!.projection
        .rates,
    ).toBeUndefined();
    expect(
      cutQuestion(held, scoring, [round], standings, 'dan', 0.04)!.projection
        .rates,
    ).toEqual({
      win: expect.closeTo(0.48),
      draw: 0.04,
      loss: expect.closeTo(0.48),
    });
  });
});
