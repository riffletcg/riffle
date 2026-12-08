import {afterEach, describe, expect, it, vi} from 'vitest';

/** Loads the registry afresh, as a build with these gated games shown would. */
async function registry(shown?: string) {
  vi.resetModules();
  if (shown !== undefined) {
    vi.stubEnv('VITE_RIFFLE_GAMES', shown);
  }
  return import('#lib/games.ts');
}

afterEach(() => vi.unstubAllEnvs());

describe('the games registry', () => {
  it('leaves a gated game out of a build that does not name it', async () => {
    const {games, unitGames, isShown, shownGames} = await registry();
    expect(Object.keys(games)).toEqual(['mtg', 'fab']);
    expect(unitGames).toEqual({});
    expect(isShown('swl')).toBe(false);
    expect(shownGames).toEqual(['mtg', 'fab']);
  });

  it('shows a gated game in a build that names it, as its own kind', async () => {
    const {isGame, isUnitGame, shownGames} = await registry('swl');
    expect(isUnitGame('swl')).toBe(true);
    expect(isGame('swl')).toBe(false);
    expect(isUnitGame('mtg')).toBe(false);
    expect(shownGames).toEqual(['mtg', 'fab', 'swl']);
  });
});

describe('the header’s current area', () => {
  it('is the nearer of two areas one page is under', async () => {
    const {currentness} = await import('#lib/navigation.ts');
    expect(currentness('/lists', '/lists/public', null)).toBeUndefined();
    expect(currentness('/lists/public', '/lists/public/x', null)).toBe('true');
    expect(currentness('/lists', '/lists/playtest', null)).toBe('true');
    expect(currentness('/cards', '/swl/units', '/[game=units]/units')).toBe(
      'true',
    );
  });
});
