<!--
  A rules page's search: its field and button, a note when this device
  cannot search, how many entries match, and the entries it found. The
  server's answer to the page's `q` is shown first; with scripts on, each
  search is answered on this device by the core in its worker as it is typed,
  and the address follows it. Where the device cannot search, the form is
  sent to the server as it is without scripts.
-->
<script lang="ts" generics="T">
  import {replaceState} from '$app/navigation';
  import {page} from '$app/state';
  import type {Snippet} from 'svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {askCore, workers} from '#lib/core.ts';
  import {latest} from '#lib/worker.ts';
  import {t} from '#lib/words.ts';
  import {search, type Found} from './rules.ts';

  interface Props {
    /** What the server found for the page's address. */
    served: {q: string; found?: Found<T>};
    /** The entries to search, read once. */
    entries: () => Promise<T[]>;
    /** What a search reads in an entry, the part weighed most first. */
    parts: (entry: T) => string[];
    /** The most entries an answer lists. */
    limit?: number;
    label: string;
    /** Says how many entries match, and how many of them are listed. */
    counted: (total: number, listed: number) => string;
    /** Shows what the search found, or what is shown while nothing is searched. */
    children: Snippet<[Found<T> | undefined]>;
  }

  const {served, entries, parts, limit, label, counted, children}: Props =
    $props();

  // The search starts as the server answered the page's address, and is the reader's from then on.
  // svelte-ignore state_referenced_locally
  let q = $state(served.q);
  // svelte-ignore state_referenced_locally
  let found = $state(served.found);
  // Whether this device failed to search, so the server searches from now on.
  let failed = $state(false);

  let listed: Promise<T[]> | undefined;
  const ask = latest(async (asked: string) => {
    listed ??= entries();
    return search(
      (q, texts) => askCore('search_text', q, texts),
      await listed,
      parts,
      asked,
      limit,
    );
  });

  /** Searches for what is in the field, on this device. */
  async function searchHere() {
    if (!workers || failed) {
      return;
    }
    const asked = q.trim();
    const address = asked
      ? `?${new URLSearchParams({q: asked})}`
      : page.url.pathname;
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address, already resolved
    replaceState(address, {});
    if (!asked) {
      found = undefined;
      return;
    }
    try {
      found = (await ask(asked)) ?? found;
    } catch (error) {
      console.error(error);
      failed = true;
    }
  }

  /** Keeps the form on the page while this device searches. */
  function submit(event: SubmitEvent) {
    if (workers && !failed) {
      event.preventDefault();
      void searchHere();
    }
  }
</script>

<form method="get" role="search" onsubmit={submit}>
  <Toolbar>
    <div class="grow">
      <label for="q">{label}</label>
      <input
        id="q"
        name="q"
        type="search"
        autocomplete="off"
        spellcheck="false"
        bind:value={q}
        oninput={searchHere}
      />
    </div>
    <button>{t('rules.searchButton')}</button>
  </Toolbar>
</form>
{#if failed}
  <Callout tone="warning" compact>{t('rules.unloaded')}</Callout>
{/if}
<p role="status" class="small">
  {#if found}
    {counted(found.total, found.entries.length)}
  {/if}
</p>
{@render children(found)}

<style>
  p:empty {
    margin: 0;
  }
</style>
