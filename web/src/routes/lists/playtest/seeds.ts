/** A seed is a whole number below this, as the engine reads one. */
export const seedLimit = 2 ** 53;

/** Picks a seed at random, for a run or a game nobody has named one for. */
export const newSeed = () => crypto.getRandomValues(new Uint32Array(1))[0];
