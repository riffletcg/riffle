<script lang="ts">
  import {resolve} from '$app/paths';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
</script>

<Head
  title={t('layout.title', {page: t('sets.title', {game: name})})}
  description={t('sets.description', {game: name})}
/>

<h1>{t('sets.title', {game: name})}</h1>
<p>{t('sets.intro', {count: data.sets.length})}</p>
<ul>
  {#each data.sets as set (set.id)}
    <li>
      <a
        href={resolve('/[game=game]/set/[set]', {
          game: params.game,
          set: set.id,
        })}
      >
        <bdi>{set.name}</bdi>
      </a>
      <span class="small">
        {set.code}{#if set.released}, {t('set.day', {
            day: new Date(set.released),
          })}{/if}
      </span>
    </li>
  {/each}
</ul>

<GameNotice game={params.game} releases={[data.release]} />
