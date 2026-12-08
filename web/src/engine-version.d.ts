declare module 'virtual:riffle-engine-version' {
  import type {Versions} from '#lib/playtest/types.ts';

  /** The rules engine's description of itself, as its `version()` gives it when the site is built. */
  const version: Versions;
  export default version;
}
