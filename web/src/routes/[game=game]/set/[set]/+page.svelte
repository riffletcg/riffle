<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import BarList from '#lib/components/BarList.svelte';
  import Columns from '#lib/components/cards/Columns.svelte';
  import SetCode from '#lib/components/cards/SetCode.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {games} from '#lib/games.ts';
  import {rarityName, setTypeName, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();

  const released = $derived(
    data.released
      ? t('set.day', {day: new Date(data.released)})
      : t('value.unknown'),
  );
  const stats = $derived([
    {label: t('card.printings'), value: data.printings.length},
    {
      label: t('set.cards'),
      value: new Set(data.printings.map(printing => printing.item_id)).size,
    },
    {label: t('set.released'), value: released},
  ]);
  const rarities = $derived.by(() => {
    const counts: Record<string, number> = {};
    for (const printing of data.printings) {
      const rarity = rarityName(printing.rarity);
      counts[rarity] = (counts[rarity] ?? 0) + 1;
    }
    return Object.entries(counts)
      .sort((a, b) => b[1] - a[1])
      .map(([label, value]) => ({label, value}));
  });
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('set.description', {
    name: data.name,
    game: t(games[params.game].name),
  })}
/>

<PageHeader eyebrow={t(games[params.game].name)} title={data.name}>
  <div class="tags">
    <SetCode code={data.code} />
    {#if data.type}
      <Badge>{setTypeName(data.type)}</Badge>
    {/if}
  </div>
  {#snippet actions()}
    <a
      class="button quiet"
      href={resolve('/[game=game]/sets', {game: params.game})}
    >
      <Icon name="sets" size={18} />
      {t('set.all')}
    </a>
  {/snippet}
</PageHeader>

<Stats {stats} />

<Columns>
  <Panel
    title={t('set.printings', {count: data.printings.length})}
    id="printings"
    flush
  >
    <Scrolling labelledby="printings">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('card.number')}</th>
            <th scope="col">{t('set.card')}</th>
            <th scope="col">{t('card.rarity')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.printings as printing (printing.product_id)}
            <tr>
              <td class="id">{printing.number}</td>
              <th scope="row">
                <a
                  href={resolve('/[game=game]/card/[item]', {
                    game: params.game,
                    item: printing.item_id,
                  })}
                >
                  <bdi>{printing.name}</bdi>
                </a>
              </th>
              <td>{rarityName(printing.rarity)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>

  {#snippet side()}
    <Panel title={t('set.byRarity')}>
      <BarList label={t('set.byRarity')} bars={rarities} />
    </Panel>
  {/snippet}
</Columns>

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }

  tbody th a {
    font-weight: 600;
  }

  .id {
    inline-size: 1%;
    color: var(--color-text-muted);
  }
</style>
