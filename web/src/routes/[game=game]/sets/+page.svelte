<script lang="ts">
  import {resolve} from '$app/paths';
  import SetCode from '#lib/components/cards/SetCode.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Toolbar from '#lib/components/Toolbar.svelte';
  import {games} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {number, setTypeName, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  type Sort = typeof data.sort;
  // The newest set comes first; a name or code reads from the start of the alphabet.
  const columns: Array<{
    sort: Sort;
    label: MessageKey;
    order: 'ascending' | 'descending';
  }> = [
    {sort: 'code', label: 'set.code', order: 'ascending'},
    {sort: 'name', label: 'sets.name', order: 'ascending'},
    {sort: 'released', label: 'set.released', order: 'descending'},
  ];
</script>

{#snippet head(column: (typeof columns)[number])}
  <th
    scope="col"
    class:number={column.sort === 'released'}
    aria-sort={data.sort === column.sort ? column.order : undefined}
  >
    <a
      href={resolve(
        `/[game=game]/sets?${new URLSearchParams(data.q ? {q: data.q, sort: column.sort} : {sort: column.sort})}`,
        {game: params.game},
      )}
      class:sorted={data.sort === column.sort}
    >
      {t(column.label)}
      <Icon name="chevron" size={14} />
    </a>
  </th>
{/snippet}

<Head
  title={t('layout.title', {page: t('sets.title', {game: name})})}
  description={t('sets.description', {game: name})}
/>

<PageHeader
  eyebrow={name}
  title={t('sets.title', {game: name})}
  subtitle={t('sets.intro', {count: data.total})}
/>

<form method="get">
  <Toolbar>
    <div class="grow">
      <label for="q">{t('sets.filter')}</label>
      <input
        id="q"
        name="q"
        type="search"
        autocomplete="off"
        spellcheck="false"
        value={data.q}
      />
    </div>
    <input type="hidden" name="sort" value={data.sort} />
    <button>{t('sets.filterButton')}</button>
  </Toolbar>
</form>

{#if data.sets.length}
  <Panel title={t('sets.shown', {count: data.sets.length})} id="sets" flush>
    <Scrolling labelledby="sets">
      <table>
        <thead>
          <tr>
            {@render head(columns[0])}
            {@render head(columns[1])}
            <th scope="col">{t('sets.type')}</th>
            <th scope="col" class="number">{t('set.cards')}</th>
            {@render head(columns[2])}
          </tr>
        </thead>
        <tbody>
          {#each data.sets as set (set.id)}
            <tr>
              <td><SetCode code={set.code} /></td>
              <th scope="row">
                <a
                  href={resolve('/[game=game]/set/[set]', {
                    game: params.game,
                    set: set.id,
                  })}
                >
                  <bdi>{set.name}</bdi>
                </a>
              </th>
              <td>{setTypeName(set.type)}</td>
              <td class="number">
                {set.cards === undefined ? t('set.noCount') : number(set.cards)}
              </td>
              <td class="number">
                {set.released
                  ? t('set.day', {day: new Date(set.released)})
                  : t('value.unknown')}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>
{:else}
  <EmptyState title={t('sets.none', {q: data.q})} icon="sets">
    <p>{t('sets.noneText')}</p>
    {#snippet actions()}
      <a class="button quiet" href={resolve('/[game=game]/sets', params)}>
        {t('set.all')}
      </a>
    {/snippet}
  </EmptyState>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  thead th {
    vertical-align: middle;
  }

  thead a {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
    min-block-size: 1.5rem;
    color: inherit;
    text-decoration: none;
  }

  thead a:hover {
    color: var(--color-link-hover);
  }

  /* The column the sets are sorted by is marked, and its arrow points the way they run. */
  thead a :global(.icon) {
    opacity: 0.35;
  }

  thead a.sorted {
    color: var(--color-text);
  }

  thead a.sorted :global(.icon) {
    opacity: 1;
  }

  th[aria-sort='ascending'] a :global(.icon) {
    transform: rotate(180deg);
  }

  tbody th a {
    font-weight: 600;
  }

  td:first-child {
    inline-size: 1%;
  }
</style>
