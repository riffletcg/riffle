<script lang="ts">
  import {resolve} from '$app/paths';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import {shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const game = $derived(games[params.game]);
  const statuses: Record<string, Parameters<typeof t>[0]> = {
    legal: 'legality.legal',
    not_legal: 'legality.not_legal',
    banned: 'legality.banned',
    restricted: 'legality.restricted',
  };
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('card.description', {name: data.name, game: t(game.name)})}
/>

<p class="small">{t(game.name)}</p>
<h1><bdi>{data.name}</bdi></h1>

{#each data.faces as face (face.name)}
  <section aria-labelledby="face-{face.name}">
    {#if data.faces.length > 1}
      <h2 id="face-{face.name}"><bdi>{face.name}</bdi></h2>
    {/if}
    <dl>
      <dt>{t('card.type')}</dt>
      <dd>{shown(face.type)}</dd>
      {#if face.cost}
        <dt>{t('card.cost')}</dt>
        <dd>{face.cost}</dd>
      {/if}
    </dl>
    {#if face.text}
      <p class="written" dir="auto">{face.text}</p>
    {:else}
      <p>{t('card.noText')}</p>
    {/if}
  </section>
{/each}

<h2>{t('card.details')}</h2>
<dl>
  {#each data.columns as column (column.label)}
    <dt>{t(column.label)}</dt>
    <dd>{shown(column.value)}</dd>
  {/each}
</dl>

<h2 id="legality">{t('card.legality')}</h2>
{#if data.legalities.length}
  <Scrolling labelledby="legality">
    <table>
      <thead>
        <tr>
          <th scope="col">{t('card.format')}</th>
          <th scope="col">{t('card.market')}</th>
          <th scope="col">{t('card.status')}</th>
        </tr>
      </thead>
      <tbody>
        {#each data.legalities as legality (legality.format + legality.market)}
          <tr>
            <td>{legality.format}</td>
            <td>{legality.market}</td>
            <td>
              {statuses[legality.status]
                ? t(statuses[legality.status])
                : legality.status}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
{:else}
  <p>{t('card.noLegality')}</p>
{/if}

<h2 id="printings">{t('card.printings')}</h2>
<Scrolling labelledby="printings">
  <table>
    <thead>
      <tr>
        <th scope="col">{t('card.set')}</th>
        <th scope="col">{t('card.number')}</th>
        <th scope="col">{t('card.lang')}</th>
        <th scope="col">{t('card.rarity')}</th>
        <th scope="col">{t('card.finishes')}</th>
        {#each Object.values(game.printings.columns) as label (label)}
          <th scope="col">{t(label)}</th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each data.printings as printing (printing.product_id)}
        <tr>
          <td>
            {#if printing.set_id}
              <a
                href={resolve('/[game=game]/set/[set]', {
                  game: params.game,
                  set: printing.set_id,
                })}
              >
                <abbr title={printing.set_name}>{printing.set}</abbr>
              </a>
            {:else}
              {t('value.unknown')}
            {/if}
          </td>
          <td>{printing.number}</td>
          <td>{shown(printing.lang)}</td>
          <td>{shown(printing.rarity)}</td>
          <td>{shown(printing.finishes)}</td>
          {#each printing.own as value, at (at)}
            <td>{shown(value)}</td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</Scrolling>

{#if data.rulings.length}
  <h2>{t('card.rulings')}</h2>
  <ul>
    {#each data.rulings as ruling (ruling.date + ruling.text)}
      <li>
        <span class="small">
          {t('card.ruled', {date: new Date(ruling.date)})}
        </span>
        <span class="written" dir="auto">{ruling.text}</span>
      </li>
    {/each}
  </ul>
{/if}

<p>
  <a
    href={resolve('/data/[dataset]/[version]/[...file]', {
      dataset: 'catalog',
      version: data.release.split('/')[1],
      file: `items/${data.item}.json`,
    })}
  >
    {t('card.json')}
  </a>
</p>

<GameNotice game={params.game} releases={[data.release]} />
