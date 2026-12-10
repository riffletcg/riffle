<!-- The site's header: the logo, the areas, the game being read, a card search, and the account. -->
<script lang="ts">
  import {asset, resolve} from '$app/paths';
  import {afterNavigate} from '$app/navigation';
  import {page} from '$app/state';
  import {games, isGame, type Game} from '#lib/games.ts';
  import {areas, currentness} from '#lib/navigation.ts';
  import {resolveStatic} from '#lib/paths.ts';
  import {t} from '#lib/words.ts';
  import CardSearch from './CardSearch.svelte';
  import GameSwitcher from './GameSwitcher.svelte';
  import Icon from './Icon.svelte';

  interface Props {
    /** Whether this is the home page, which opens with the logo large and alone. */
    home: boolean;
  }

  const {home}: Props = $props();

  const game = $derived.by(() => {
    const named = page.params.game;
    return named && isGame(named) ? named : undefined;
  });
  // Away from a game's pages, the search box searches the first game.
  const searched = $derived(game ?? (Object.keys(games)[0] as Game));
  // The search page has its own box, so the header leaves its out.
  const searching = $derived(page.route.id === '/[game=game]/search');

  let open = $state(false);

  afterNavigate(() => (open = false));

  function escape(event: KeyboardEvent) {
    if (open && event.key === 'Escape') {
      open = false;
      document.getElementById('menu-button')?.focus();
    }
  }
</script>

<svelte:window onkeydown={escape} />

<header class="site" class:home>
  <div class="bar">
    <a class="wordmark" href={resolve('/')}>
      <img
        src={asset('wordmark.svg')}
        alt={t('site.name')}
        width="392"
        height="87"
      />
    </a>

    {#if !home}
      <button
        id="menu-button"
        type="button"
        class="menu quiet"
        aria-expanded={open}
        aria-controls="site-nav"
        onclick={() => (open = !open)}
      >
        <Icon name={open ? 'close' : 'menu'} />
        <span class="visually-hidden">{t('layout.menu')}</span>
      </button>
    {/if}

    <nav id="site-nav" aria-label={t('layout.areas')} class:open>
      {#if !home}
        <GameSwitcher current={game} />
      {/if}
      <ul>
        {#each areas as area (area.path)}
          <li>
            <!-- eslint-disable svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter -->
            <a
              href={resolveStatic(area.path)}
              aria-current={currentness(
                area.path,
                page.url.pathname,
                page.route.id,
              )}
            >
              {t(area.label)}
            </a>
            <!-- eslint-enable svelte/no-navigation-without-resolve -->
          </li>
        {/each}
      </ul>
    </nav>

    {#if !home}
      {#if !searching}
        <div class="search"><CardSearch game={searched} /></div>
      {/if}
      <a
        class="account"
        href={resolve('/account')}
        aria-label={t('nav.account')}
        aria-current={currentness('/account', page.url.pathname, null)}
      >
        <Icon name="account" />
        <span aria-hidden="true">{t('nav.account')}</span>
      </a>
    {/if}
  </div>
</header>

<style>
  header {
    position: sticky;
    z-index: 2;
    inset-block-start: 0;
    border-block-end: 0.0625rem solid var(--color-line);
    background: rgb(255 255 255 / 0.94);
    backdrop-filter: saturate(1.4) blur(0.75rem);
  }

  .bar {
    display: grid;
    grid-template-areas: 'brand nav search account';
    grid-template-columns: auto auto minmax(10rem, 1fr) auto;
    align-items: center;
    gap: var(--space-3);
    max-inline-size: var(--frame);
    min-block-size: var(--header-height);
    margin-inline: auto;
    padding-inline: var(--space-3);
  }

  .wordmark {
    grid-area: brand;
    display: block;
    padding-block: var(--space-1);
    border-radius: var(--radius-small);
  }

  .wordmark img {
    display: block;
    block-size: 1.625rem;
    inline-size: auto;
    max-inline-size: 100%;
  }

  nav {
    grid-area: nav;
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  ul {
    display: flex;
    gap: var(--space-0-5);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li + li {
    margin: 0;
  }

  nav a {
    position: relative;
    display: flex;
    align-items: center;
    min-block-size: var(--target);
    padding-inline: var(--space-1-5);
    border-radius: var(--radius-small);
    color: var(--color-text-muted);
    font-size: var(--size-small);
    font-weight: 550;
    text-decoration: none;
    white-space: nowrap;
  }

  nav a:hover {
    background: var(--color-sunken);
    color: var(--color-text);
  }

  nav a[aria-current] {
    color: var(--color-text);
    font-weight: 650;
  }

  /* The current area is underlined in the brand's purple along the header's bottom edge. */
  nav a[aria-current]::after {
    content: '';
    position: absolute;
    inset-inline: var(--space-1-5);
    inset-block-end: calc((var(--target) - var(--header-height)) / 2);
    block-size: 0.125rem;
    border-radius: var(--radius-pill);
    background: var(--color-brand);
  }

  .search {
    grid-area: search;
    justify-self: end;
    inline-size: 100%;
    max-inline-size: 22rem;
  }

  .account {
    grid-area: account;
    display: flex;
    align-items: center;
    gap: var(--space-1);
    min-block-size: var(--target);
    padding-inline: var(--space-1-5);
    border: 0.0625rem solid var(--color-line-strong);
    border-radius: var(--radius-small);
    color: var(--color-text);
    font-size: var(--size-small);
    font-weight: 600;
    text-decoration: none;
    white-space: nowrap;
  }

  .account:hover,
  .account[aria-current] {
    border-color: var(--color-field);
    background: var(--color-shade);
    color: var(--color-text);
  }

  .menu {
    display: none;
    grid-area: menu;
    min-inline-size: var(--target);
    padding: 0;
  }

  /* Where the header is narrower, the account is its drawing alone, which the link's name says in words. */
  @media (width < 80rem) {
    .bar {
      gap: var(--space-2);
    }

    .account {
      min-inline-size: var(--target);
      justify-content: center;
      padding-inline: 0;
    }

    .account span {
      display: none;
    }

    nav {
      gap: var(--space-1);
    }

    nav a {
      padding-inline: var(--space-1);
    }
  }

  /*
   * On a phone or a tablet the header scrolls away. The logo, the account, and
   * the menu button share the first row, and the search has the last to
   * itself; the areas open between them. Without scripts the button cannot
   * work, so the areas stay open.
   */
  @media (width < 62rem) {
    header {
      position: static;
    }

    .bar {
      grid-template-areas:
        'brand account menu'
        'nav nav nav'
        'search search search';
      grid-template-columns: 1fr auto auto;
      gap: var(--space-1) var(--space-1);
      padding: var(--space-1) var(--space-2) var(--space-1-5);
    }

    .search {
      max-inline-size: none;
    }

    nav {
      flex-direction: column;
      align-items: stretch;
      gap: var(--space-1);
      padding-block: var(--space-1);
      border-block: 0.0625rem solid var(--color-line);
    }

    nav ul {
      flex-direction: column;
    }

    nav a {
      padding-inline: var(--space-1-5);
      font-size: var(--size-text);
    }

    nav a[aria-current] {
      background: var(--color-tint);
      color: var(--color-link-hover);
    }

    nav a[aria-current]::after {
      inset-block: var(--space-1);
      inset-inline: 0 auto;
      block-size: auto;
      inline-size: 0.1875rem;
    }

    nav :global(.games summary) {
      justify-content: space-between;
    }

    nav :global(.games ul) {
      position: static;
      margin-block-start: var(--space-0-5);
      box-shadow: none;
    }
  }

  @media (width < 62rem) and (scripting: enabled) {
    .menu {
      display: inline-flex;
    }

    header:not(.home) nav:not(.open) {
      display: none;
    }
  }

  /* The home page opens with the logo and name, centred and large, and the areas below. */
  header.home {
    position: static;
    border: 0;
    background: none;
    backdrop-filter: none;
  }

  header.home .bar {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding-block: var(--space-7) var(--space-1);
  }

  header.home .wordmark img {
    block-size: clamp(3.25rem, 2.5rem + 3vw, 5rem);
  }

  header.home nav,
  header.home nav ul {
    flex-direction: row;
    flex-wrap: wrap;
    justify-content: center;
    padding: 0;
    border: 0;
  }

  header.home nav {
    display: flex;
  }

  header.home nav a {
    padding-inline: var(--space-2);
    border-radius: var(--radius-pill);
    font-size: var(--size-text);
  }

  /* On a phone the home page's areas still fit one row. */
  @media (width < 36rem) {
    header.home nav ul {
      gap: 0;
    }

    header.home nav a {
      padding-inline: var(--space-1);
      font-size: 0.9375rem;
    }
  }

  header.home nav a:hover {
    background: var(--color-tint);
    color: var(--color-link-hover);
  }
</style>
