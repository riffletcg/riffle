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
  title={t('layout.title', {page: t('metagame.title', {game: name})})}
  description={t('metagame.description', {game: name})}
/>

<h1>{t('metagame.title', {game: name})}</h1>
<p>{t('metagame.intro', {count: data.events.length})}</p>
<ul>
  {#each data.events as event (event.id)}
    <li>
      <a
        href={resolve('/[game=game]/event/[event]', {
          game: params.game,
          event: event.id,
        })}
      >
        <bdi>{event.name}</bdi>
      </a>
      <span class="small">
        {t('metagame.event', {
          format: event.format,
          date: new Date(event.date),
          players: event.players ?? 'none',
        })}
      </span>
    </li>
  {/each}
</ul>

<GameNotice game={params.game} releases={[data.release]} />
