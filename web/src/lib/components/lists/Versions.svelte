<!-- A saved list's versions, newest first, each to open, and what changed between any two. -->
<script lang="ts">
  import {askCore} from '#lib/core.ts';
  import {compare, type SavedVersion} from '#lib/lists.ts';
  import type {Shown} from '#lib/saved.ts';
  import {latest} from '#lib/worker.ts';
  import {t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';

  interface Props {
    /** The list's versions, newest first. */
    versions: Shown<SavedVersion>[];
    onopen: (version: Shown<SavedVersion>) => void;
  }

  const {versions, onopen}: Props = $props();

  let left = $state<string>();
  let right = $state<string>();

  let differences = $state<ReturnType<typeof compare>>();
  const comparing = latest(async (a: SavedVersion, b: SavedVersion) => {
    const [before, after] = await Promise.all([
      askCore('parse_list', a.game, a.text),
      askCore('parse_list', b.game, b.text),
    ]);
    return compare(before, after);
  });

  $effect(() => {
    const a = versions.find(v => v.id === left);
    const b = versions.find(v => v.id === right);
    if (!a || !b) {
      differences = undefined;
      return;
    }
    void comparing(a.record, b.record).then(answer => {
      differences = answer ?? differences;
    });
  });

  const savedAt = (version: Shown<SavedVersion>) =>
    t('lists.version', {saved: new Date(version.record.saved_at)});
</script>

<h3 id="history">{t('lists.history', {count: versions.length})}</h3>
<ol class="versions" aria-labelledby="history">
  {#each versions as version (version.id)}
    <li>
      <span>{savedAt(version)}</span>
      {#if version.current}<Badge tone="brand">{t('lists.current')}</Badge>{/if}
      <button type="button" class="quiet" onclick={() => onopen(version)}>
        {t('lists.open')}
      </button>
    </li>
  {/each}
</ol>
{#if versions.length > 1}
  <form class="compare" onsubmit={event => event.preventDefault()}>
    <div>
      <label for="left">{t('lists.from')}</label>
      <select id="left" bind:value={left}>
        {#each versions as version (version.id)}
          <option value={version.id}>{savedAt(version)}</option>
        {/each}
      </select>
    </div>
    <div>
      <label for="right">{t('lists.to')}</label>
      <select id="right" bind:value={right}>
        {#each versions as version (version.id)}
          <option value={version.id}>{savedAt(version)}</option>
        {/each}
      </select>
    </div>
  </form>
  {#if differences}
    <ul class="differences">
      {#each differences as difference (difference.section + difference.name)}
        <li>{t('lists.difference', difference)}</li>
      {:else}
        <li>{t('lists.same')}</li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .versions {
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .versions li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding-block: var(--space-1);
    border-block-end: 0.0625rem solid var(--color-line);
  }

  .versions span {
    flex: 1 1 auto;
  }

  .compare {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: 0 var(--space-2);
    margin-block-start: var(--space-2);
  }
</style>
