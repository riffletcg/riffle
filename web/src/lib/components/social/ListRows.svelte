<!-- Lists people shared, each linked to its page, with how much of each the reader's collection holds once their device has compared it, and the choice to show only those they hold all of. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import type {Names} from '#lib/people.ts';
  import type {Account} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import EmptyState from '../EmptyState.svelte';
  import Compare from './Compare.svelte';
  import {about, ownedOf, type Shared} from './lists.ts';
  import PersonLink from './PersonLink.svelte';

  interface Props {
    lists: Shared[];
    /** The id of the heading that names the lists. */
    labelledby: string;
    me?: string;
    names: Names;
    account?: Account;
    search?: string;
    /** What is said when there are no lists. */
    none: string;
  }

  const {lists, labelledby, me, names, account, search, none}: Props = $props();

  let owned = $state<Map<string, Map<string, number>>>();
  let onlyOwned = $state(false);

  // Each list with how much of it the collection holds, once that is known.
  const rows = $derived(
    lists.map(list => ({
      list,
      held:
        owned && list.version
          ? ownedOf(list.version, owned.get(list.game) ?? new Map())
          : undefined,
    })),
  );
  const shown = $derived(
    onlyOwned
      ? rows.filter(({held}) => held && held.owned === held.total)
      : rows,
  );
</script>

<Compare
  {account}
  {search}
  games={lists.map(list => list.game)}
  onowned={read => (owned = read)}
/>
{#if owned}
  <label>
    <input type="checkbox" bind:checked={onlyOwned} />
    {t('social.onlyOwned')}
  </label>
{/if}

{#if shown.length}
  <ul class="rows" aria-labelledby={labelledby}>
    {#each shown as { list, held } (`${list.space_id}/${list.list_id}`)}
      <li>
        <a
          href={resolve('/lists/public/[space]/[list]', {
            space: list.space_id,
            list: list.list_id,
          })}
        >
          <bdi>{list.name}</bdi>
        </a>
        <span class="small">
          {about(list)}
          {t('social.list.by')}
          <PersonLink id={list.space_id} {me} {names} place="inside" />
        </span>
        {#if held}
          <span class="small held">
            {t('social.owned', held)}
          </span>
        {/if}
      </li>
    {/each}
  </ul>
{:else}
  <EmptyState title={onlyOwned ? t('social.noneOwned') : none} icon="lists" />
{/if}

<style>
  .rows {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows li {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
    padding-block: var(--space-1-5);
  }

  .rows li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .held {
    font-weight: 600;
  }
</style>
