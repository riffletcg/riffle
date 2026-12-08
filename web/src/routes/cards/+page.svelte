<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import LinkTiles from '#lib/components/LinkTiles.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {games, type Game} from '#lib/games.ts';
  import {gamePages, unitGamePages} from '#lib/navigation.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  // Each game's pages, as tiles: a card game's, then a game built from units'.
  const shown = $derived([
    ...(Object.keys(games) as Game[]).map(game => ({
      game,
      name: t(games[game].name),
      tiles: [
        ...gamePages.map(each => ({
          href: resolve(each.route, {game}),
          icon: each.icon,
          title: t(each.label),
          text: t(each.description),
        })),
        {
          href: `${resolve('/tools')}?game=${game}`,
          icon: 'chart' as const,
          title: t('tools.title'),
          text: t('tools.forGame', {game: t(games[game].name)}),
        },
      ],
    })),
    ...data.unitGames.map(({game, name}) => ({
      game,
      name,
      tiles: unitGamePages.map(each => ({
        href: resolve(each.route, {game}),
        icon: each.icon,
        title: t(each.label),
        text: t(each.description),
      })),
    })),
  ]);
</script>

<Head
  title={t('layout.title', {page: t('cards.title')})}
  description={t('cards.description')}
/>

<PageHeader title={t('cards.title')} subtitle={t('cards.description')}>
  <p class="small">{t('cards.intro')}</p>
</PageHeader>

{#each shown as each (each.game)}
  <Panel title={each.name}>
    <LinkTiles tiles={each.tiles} />
  </Panel>
{/each}
