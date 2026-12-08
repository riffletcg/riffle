<!-- One changelog's versions, newest first, each with its changes by kind. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import {t} from '#lib/words.ts';
  import type {Version} from './changelog.ts';

  interface Props {
    versions: Version[];
  }

  const {versions}: Props = $props();

  const versionName = (name: string, date?: string) =>
    name === 'Unreleased'
      ? t('changelog.unreleased')
      : date
        ? t('changelog.released', {version: name, day: new Date(date)})
        : t('changelog.version', {version: name});
</script>

{#each versions as version (version.name)}
  <Panel title={versionName(version.name, version.date)} level={3}>
    {#each version.kinds as kind (kind.kind)}
      <h4>{t('changelog.kind', {kind: kind.kind})}</h4>
      <ul>
        {#each kind.entries as entry, at (at)}
          <li>
            {#each entry as run, part (part)}
              {#if run.code}<code>{run.text}</code>{:else}{run.text}{/if}
            {/each}
          </li>
        {/each}
      </ul>
    {/each}
  </Panel>
{/each}

<style>
  h4 {
    margin-block: var(--space-2) var(--space-1);
  }

  h4:first-child {
    margin-block-start: 0;
  }

  li {
    margin-block-end: var(--space-1);
  }
</style>
