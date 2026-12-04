<script lang="ts">
  import {resolve} from '$app/paths';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('set.description', {
    name: data.name,
    game: t(games[params.game].name),
  })}
/>

<p class="small">{t(games[params.game].name)}</p>
<h1><bdi>{data.name}</bdi></h1>
<dl>
  <dt>{t('set.code')}</dt>
  <dd>{data.code}</dd>
  <dt>{t('set.released')}</dt>
  <dd>
    {data.released
      ? t('set.day', {day: new Date(data.released)})
      : t('value.unknown')}
  </dd>
</dl>

<h2 id="printings">{t('set.printings', {count: data.printings.length})}</h2>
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
          <td>{printing.number}</td>
          <td>
            <a
              href={resolve('/[game=game]/card/[item]', {
                game: params.game,
                item: printing.item_id,
              })}
            >
              <bdi>{printing.name}</bdi>
            </a>
          </td>
          <td>{shown(printing.rarity)}</td>
        </tr>
      {/each}
    </tbody>
  </table>
</Scrolling>

<p>
  <a href={resolve('/[game=game]/sets', {game: params.game})}>{t('set.all')}</a>
</p>

<GameNotice game={params.game} releases={[data.release]} />
