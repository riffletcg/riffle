<!-- The header's search box, which opens a game's search page with the words typed; the / key reaches it. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import {longestSearch} from '#lib/catalog.ts';
  import {games, type Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Icon from './Icon.svelte';

  interface Props {
    game: Game;
  }

  const {game}: Props = $props();

  const label = $derived(t('search.title', {game: t(games[game].name)}));
  let field = $state<HTMLInputElement>();

  // The / key puts the cursor in the box, unless the reader is already typing somewhere.
  function shortcut(event: KeyboardEvent) {
    const target = event.target as HTMLElement;
    const typing =
      target.isContentEditable ||
      ['INPUT', 'SELECT', 'TEXTAREA'].includes(target.tagName);
    if (event.key === '/' && !typing && !event.metaKey && !event.ctrlKey) {
      event.preventDefault();
      field?.focus();
    }
  }
</script>

<svelte:window onkeydown={shortcut} />

<form
  class="search"
  method="get"
  role="search"
  aria-label={label}
  action={resolve('/[game=game]/search', {game})}
>
  <Icon name="search" size={18} />
  <input
    bind:this={field}
    name="q"
    type="search"
    aria-label={label}
    placeholder={t('cards.search')}
    autocomplete="off"
    spellcheck="false"
    enterkeyhint="search"
    maxlength={longestSearch}
  />
  <kbd aria-hidden="true">/</kbd>
</form>

<style>
  .search {
    position: relative;
    display: flex;
    align-items: center;
  }

  .search > :global(.icon) {
    position: absolute;
    inset-inline-start: var(--space-1-5);
    color: var(--color-text-muted);
    pointer-events: none;
  }

  input {
    margin: 0;
    max-inline-size: none;
    padding-inline: 2.5rem 2.25rem;
    border-color: var(--color-line-strong);
    background: var(--color-shade);
    font-size: var(--size-small);
  }

  input:hover {
    border-color: var(--color-field);
  }

  input:focus-visible {
    background: var(--color-surface);
  }

  kbd {
    position: absolute;
    inset-inline-end: var(--space-1-5);
    color: var(--color-text-muted);
    pointer-events: none;
  }

  /* The hint goes once the reader types, and on a touch screen, which has no / key to press. */
  input:not(:placeholder-shown) + kbd,
  input:focus + kbd {
    display: none;
  }

  @media (pointer: coarse), (width < 62rem) {
    kbd {
      display: none;
    }
  }
</style>
