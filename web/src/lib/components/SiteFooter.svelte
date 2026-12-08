<!-- The site's footer: links in columns, the publishers' notice, and the version and licence. -->
<script lang="ts" module>
  import type {MessageKey} from '#lib/i18n.ts';

  /** The publisher's notice every page carries in its footer, so no part of a page repeats it. */
  export const siteNotice: MessageKey = 'notice.wizards';
</script>

<script lang="ts">
  import {asset, resolve} from '$app/paths';
  import {page} from '$app/state';
  import {games, type Game} from '#lib/games.ts';
  import {about, project, type NavigationLink} from '#lib/navigation.ts';
  import {resolveStatic} from '#lib/paths.ts';
  import {site} from '#lib/site.ts';
  import {t} from '#lib/words.ts';
  import Message from './Message.svelte';

  interface Props {
    /** Whether the page is drawn alone, as a stream overlay is, with the notice and nothing else. */
    bare: boolean;
  }

  const {bare}: Props = $props();

  interface Link {
    href: string;
    text: string;
  }

  const pages = (links: NavigationLink[]): Link[] =>
    links.map(link => ({href: resolveStatic(link.path), text: t(link.label)}));
  const gameLinks = $derived(
    (Object.keys(games) as Game[]).map(game => ({
      href: resolve('/[game=game]/search', {game}),
      text: t(games[game].name),
    })),
  );
</script>

<!-- A column's title is not a name for its list, so a field elsewhere on the page with the same words keeps its own. -->
{#snippet column(title: string, links: Link[])}
  <div class="column">
    <p class="title">{title}</p>
    <ul>
      {#each links as link (link.href)}
        <li>
          <!-- eslint-disable svelte/no-navigation-without-resolve -- each address is resolved where the column is made -->
          <a
            href={link.href}
            aria-current={page.url.pathname === link.href ? 'page' : undefined}
          >
            {link.text}
          </a>
          <!-- eslint-enable svelte/no-navigation-without-resolve -->
        </li>
      {/each}
    </ul>
  </div>
{/snippet}

<footer class="site" class:bare>
  <div class="frame">
    {#if !bare}
      <div class="top">
        <div class="brand">
          <a class="wordmark" href={resolve('/')}>
            <img
              src={asset('wordmark.svg')}
              alt={t('site.name')}
              width="392"
              height="87"
              loading="lazy"
            />
          </a>
          <p>{t('layout.independent')}</p>
        </div>
        <nav aria-label={t('layout.about')}>
          {@render column(t('layout.games'), gameLinks)}
          {@render column(t('site.name'), pages(project))}
          {@render column(t('layout.policies'), pages(about))}
        </nav>
      </div>
    {/if}
    <div class="notices">
      {#if bare}
        <p>{t('layout.independent')}</p>
      {/if}
      <p>{t(siteNotice)}</p>
      {#if !bare}
        <p><Message id="layout.version" values={{version: site.version}} /></p>
        <p>{t('layout.copyright')}</p>
      {/if}
    </div>
  </div>
</footer>

<style>
  footer {
    border-block-start: 0.0625rem solid var(--color-line);
    background: var(--color-surface);
    color: var(--color-text-muted);
    font: var(--size-small) / var(--leading-text) var(--font-text);
  }

  .frame {
    max-inline-size: var(--frame);
    margin-inline: auto;
    padding: var(--space-6) var(--space-3) var(--space-4);
  }

  .top {
    display: grid;
    grid-template-columns: minmax(14rem, 1fr) 2fr;
    gap: var(--space-4);
    padding-block-end: var(--space-4);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .wordmark {
    display: inline-block;
    margin-block-end: var(--space-1-5);
  }

  .wordmark img {
    display: block;
    block-size: 1.5rem;
    inline-size: auto;
  }

  .brand p {
    max-inline-size: 18rem;
  }

  nav {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: var(--space-3);
  }

  .title {
    margin-block-end: var(--space-1);
    color: var(--color-text);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li + li {
    margin: 0;
  }

  /* Each link is tall enough to be an easy target, though the words are small. */
  ul a {
    display: inline-flex;
    align-items: center;
    min-block-size: 2.25rem;
    color: var(--color-text-muted);
    text-decoration: none;
  }

  ul a:hover {
    color: var(--color-link-hover);
    text-decoration: underline;
  }

  ul a[aria-current='page'] {
    color: var(--color-text);
    font-weight: 650;
  }

  .notices {
    padding-block-start: var(--space-3);
  }

  .notices p {
    max-inline-size: 52rem;
    margin-block-end: var(--space-1);
    font-size: var(--size-xs);
  }

  .bare .frame {
    padding-block: var(--space-2);
  }

  .bare .notices {
    padding: 0;
  }

  @media (width < 48rem) {
    .frame {
      padding-inline: var(--space-2);
      padding-block-start: var(--space-4);
    }

    .top {
      grid-template-columns: 1fr;
    }
  }
</style>
