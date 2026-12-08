<script lang="ts">
  import '#lib/styles/fonts.css';
  import '#lib/styles/site.css';
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import {onMount} from 'svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import SiteFooter from '#lib/components/SiteFooter.svelte';
  import SiteHeader from '#lib/components/SiteHeader.svelte';
  import {t} from '#lib/words.ts';
  import {unread, watchUnread} from './notifications/unread.ts';
  import type {LayoutProps} from './$types';

  const {children, data}: LayoutProps = $props();

  const home = $derived(page.url.pathname === '/');

  // The count is read by the page's script, so that every page stays the same for every reader.
  onMount(watchUnread);
</script>

{#if !page.data.bare}
  <a class="skip" href="#content">{t('layout.skip')}</a>
  <SiteHeader {home} />
  {#if $unread.count && page.route.id !== '/notifications'}
    <p class="unread">
      <a href={resolve('/notifications')}>
        <Icon name="info" size={16} />
        {t('notifications.unread', {
          count: $unread.count,
          more: $unread.more ? 'yes' : 'no',
        })}
      </a>
    </p>
  {/if}
{/if}

<main id="content" tabindex="-1" class:home>
  {#if data.stale}
    <div class="stale">
      <Callout tone="warning">{t('release.stale')}</Callout>
    </div>
  {/if}
  {@render children()}
</main>

<SiteFooter bare={Boolean(page.data.bare)} />

<style>
  main {
    flex: 1;
    inline-size: 100%;
    max-inline-size: var(--frame);
    margin-inline: auto;
    padding: var(--space-5) var(--space-3) var(--space-8);
  }

  main.home {
    padding-block-start: var(--space-4);
  }

  .stale {
    margin-block-end: var(--space-3);
  }

  @media (width < 48rem) {
    main {
      padding: var(--space-3) var(--space-2) var(--space-6);
    }
  }

  /* New notices are told of in a line under the header, at its end. */
  .unread {
    inline-size: 100%;
    max-inline-size: var(--frame);
    margin: var(--space-1) auto 0;
    padding-inline: var(--space-3);
    font-size: var(--size-small);
    font-weight: 600;
    text-align: end;
  }

  .unread a {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
    min-block-size: var(--target);
  }

  .skip {
    position: absolute;
    z-index: 3;
    inset-block-start: var(--space-1);
    inset-inline-start: var(--space-1);
    padding: var(--space-1) var(--space-2);
    border-radius: var(--radius-small);
    background: var(--color-surface);
    box-shadow: var(--shadow-overlay);
    font-weight: 600;
  }

  /* The skip link stays off the screen until the keyboard reaches it. */
  .skip:not(:focus) {
    clip-path: inset(50%);
    block-size: 1px;
    inline-size: 1px;
    overflow: hidden;
    white-space: nowrap;
  }
</style>
