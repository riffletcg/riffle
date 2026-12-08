<script lang="ts">
  import '#lib/styles/site.css';
  import {page} from '$app/state';
  import SiteFooter from '#lib/components/SiteFooter.svelte';
  import SiteHeader from '#lib/components/SiteHeader.svelte';
  import {t} from '#lib/words.ts';
  import type {LayoutProps} from './$types';

  const {children}: LayoutProps = $props();

  const home = $derived(page.url.pathname === '/');
</script>

{#if !page.data.bare}
  <a class="skip" href="#content">{t('layout.skip')}</a>
  <SiteHeader {home} />
{/if}

<main id="content" tabindex="-1" class:home>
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

  @media (width < 48rem) {
    main {
      padding: var(--space-3) var(--space-2) var(--space-6);
    }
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
