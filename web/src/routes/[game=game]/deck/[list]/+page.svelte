<script lang="ts">
  import {resolve} from '$app/paths';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const title = $derived(
    t('deck.title', {
      archetype: data.archetype ?? 'none',
      rank: data.rank ?? 'none',
    }),
  );
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('deck.description', {game: t(games[params.game].name)})}
/>

<p class="small">{t(games[params.game].name)}</p>
<h1>{title}</h1>
<dl>
  <dt>{t('event.archetype')}</dt>
  <dd>{shown(data.archetype)}</dd>
  <dt>{t('event.record')}</dt>
  <dd>{t('event.wins', data.record)}</dd>
</dl>
<p>
  <a
    href={resolve('/[game=game]/event/[event]', {
      game: params.game,
      event: data.event,
    })}
  >
    {t('deck.event')}
  </a>
</p>

{#each data.sections as section (section.section)}
  <h2>{t('deck.section', {section: section.section, count: section.count})}</h2>
  <ul class="entries">
    {#each section.lines as line (line.line)}
      <li>
        {line.count}
        {#if line.item}
          <a
            href={resolve('/[game=game]/card/[item]', {
              game: params.game,
              item: line.item,
            })}
          >
            <bdi>{line.name}</bdi>
          </a>
        {:else}
          <bdi>{line.name}</bdi>
        {/if}
      </li>
    {/each}
  </ul>
{/each}

<h2 id="as-text">{t('deck.text')}</h2>
<p>{t('deck.textExplain')}</p>
<Scrolling labelledby="as-text"><pre>{data.text}</pre></Scrolling>

<GameNotice game={params.game} releases={[data.release]} />

<style>
  pre {
    padding: var(--space-1);
    border: 0.0625rem solid var(--color-line);
    font-size: var(--size-small);
  }
</style>
