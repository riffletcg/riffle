<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import LinkTiles from '#lib/components/LinkTiles.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {games, type Game} from '#lib/games.ts';
  import {gamePages} from '#lib/navigation.ts';
  import {t} from '#lib/words.ts';

  const shown = Object.keys(games) as Game[];
</script>

<Head
  title={t('layout.title', {page: t('cards.title')})}
  description={t('cards.description')}
/>

<PageHeader title={t('cards.title')} subtitle={t('cards.description')}>
  <p class="small">{t('cards.intro')}</p>
</PageHeader>

{#each shown as game (game)}
  <Panel title={t(games[game].name)}>
    <LinkTiles
      tiles={gamePages.map(each => ({
        href: resolve(each.route, {game}),
        icon: each.icon,
        title: t(each.label),
        text: t(each.description),
      }))}
    />
  </Panel>
{/each}
