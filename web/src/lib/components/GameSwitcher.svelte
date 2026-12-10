<!-- The header's choice of game: it names the game being read and opens the same page of another. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import {afterNavigate} from '$app/navigation';
  import {page} from '$app/state';
  import {games, type Game} from '#lib/games.ts';
  import {matchingGamePage} from '#lib/navigation.ts';
  import {t} from '#lib/words.ts';
  import Icon from './Icon.svelte';

  interface Props {
    /** The game the page is about, if it is about one. */
    current?: Game;
  }

  const {current}: Props = $props();

  const shown = Object.keys(games) as Game[];
  const target = $derived(matchingGamePage(page.route.id));

  let open = $state(false);
  let details = $state<HTMLDetailsElement>();

  afterNavigate(() => (open = false));

  // The list closes when the reader clicks elsewhere or presses Escape, as a menu does.
  function dismiss(event: Event) {
    if (open && !details?.contains(event.target as Node)) {
      open = false;
    }
  }

  function escape(event: KeyboardEvent) {
    if (open && event.key === 'Escape') {
      open = false;
      details?.querySelector('summary')?.focus();
    }
  }
</script>

<svelte:window onclick={dismiss} onkeydown={escape} />

<details class="games" bind:open bind:this={details}>
  <summary>
    {#if current}
      <span class="visually-hidden">{t('layout.game')}</span>
      <span class="name">{t(games[current].name)}</span>
    {:else}
      <span class="name">{t('layout.games')}</span>
    {/if}
    <Icon name="chevron" size={16} />
  </summary>
  <ul>
    {#each shown as game (game)}
      <li>
        <a
          href={resolve(target, {game})}
          aria-current={game === current ? 'true' : undefined}
        >
          {t(games[game].name)}
          {#if game === current}<Icon name="check" size={16} />{/if}
        </a>
      </li>
    {/each}
  </ul>
</details>

<style>
  .games {
    position: relative;
  }

  summary {
    display: flex;
    align-items: center;
    gap: var(--space-0-5);
    min-block-size: var(--target);
    padding-inline: var(--space-1-5) var(--space-1);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-small);
    background: var(--color-shade);
    color: var(--color-text);
    font-size: var(--size-small);
    font-weight: 600;
    white-space: nowrap;
    list-style: none;
    cursor: pointer;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary:hover {
    border-color: var(--color-line-strong);
    background: var(--color-surface);
  }

  summary :global(.icon) {
    color: var(--color-text-muted);
    transition: transform 120ms var(--ease);
  }

  [open] summary :global(.icon) {
    transform: rotate(180deg);
  }

  ul {
    position: absolute;
    z-index: 3;
    inset-block-start: calc(100% + var(--space-0-5));
    inset-inline-start: 0;
    min-inline-size: 15rem;
    margin: 0;
    padding: var(--space-0-5);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius);
    background: var(--color-surface);
    box-shadow: var(--shadow-overlay);
    list-style: none;
  }

  li + li {
    margin: 0;
  }

  a {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    min-block-size: var(--target);
    padding-inline: var(--space-1-5);
    border-radius: var(--radius-small);
    color: var(--color-text);
    font-size: var(--size-small);
    font-weight: 500;
    text-decoration: none;
  }

  a:hover {
    background: var(--color-tint);
    color: var(--color-link-hover);
  }

  a[aria-current] {
    color: var(--color-link);
    font-weight: 650;
  }
</style>
