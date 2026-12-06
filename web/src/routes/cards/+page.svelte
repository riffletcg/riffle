<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import {games, type Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';

  const shown = Object.keys(games) as Game[];
</script>

<Head
  title={t('layout.title', {page: t('cards.title')})}
  description={t('cards.description')}
/>

<h1>{t('cards.title')}</h1>
<p>{t('cards.intro')}</p>

{#each shown as game (game)}
  <h2>{t(games[game].name)}</h2>
  <ul>
    <li>
      <a href={resolve('/[game=game]/search', {game})}>{t('cards.search')}</a>
    </li>
    <li>
      <a href={resolve('/[game=game]/sets', {game})}>{t('cards.sets')}</a>
    </li>
    <li>
      <a href={resolve('/[game=game]/metagame', {game})}>
        {t('cards.metagame')}
      </a>
    </li>
    <li>
      <a href={resolve('/[game=game]/photos', {game})}>{t('cards.photos')}</a>
    </li>
  </ul>
{/each}
