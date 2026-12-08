<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import Columns from '#lib/components/cards/Columns.svelte';
  import SetCode from '#lib/components/cards/SetCode.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ManaCost from '#lib/components/ManaCost.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {finishName, rarityName, shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const game = $derived(games[params.game]);
  const statuses: Record<string, {words: MessageKey; tone: Tone}> = {
    legal: {words: 'legality.legal', tone: 'good'},
    not_legal: {words: 'legality.not_legal', tone: 'neutral'},
    banned: {words: 'legality.banned', tone: 'bad'},
    restricted: {words: 'legality.restricted', tone: 'warning'},
  };

  // A card of two faces is written as its two halves, as the card prints them.
  const halves = (values: Array<string | undefined>) =>
    values.filter(Boolean).join(' // ');
  const types = $derived(halves(data.faces.map(face => face.type)));
  const cost = $derived(halves(data.faces.map(face => face.cost)));
  const rarities = $derived([
    ...new Set(
      data.printings.flatMap(printing =>
        printing.rarity ? [String(printing.rarity)] : [],
      ),
    ),
  ]);
  // The market is named only when the card's legality differs between them.
  const markets = $derived(
    new Set(data.legalities.map(legality => legality.market)).size > 1,
  );
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('card.description', {name: data.name, game: t(game.name)})}
/>

<PageHeader eyebrow={t(game.name)} title={data.name} subtitle={types}>
  <div class="tags">
    {#if cost}
      <span class="cost"><ManaCost {cost} /></span>
    {/if}
    {#each rarities as rarity (rarity)}
      <Badge>{rarityName(rarity)}</Badge>
    {/each}
    <Badge tone="brand">
      {t('set.printings', {count: data.printings.length})}
    </Badge>
  </div>
  {#snippet actions()}
    <a
      class="button quiet"
      href={resolve('/data/[dataset]/[version]/[...file]', {
        dataset: 'catalog',
        version: data.release.split('/')[1],
        file: `items/${data.item}.json`,
      })}
    >
      <Icon name="code" size={18} />
      {t('card.json')}
    </a>
  {/snippet}
</PageHeader>

<Columns>
  <Panel title={t('card.text')}>
    {#each data.faces as face (face.name)}
      <div class="face">
        {#if data.faces.length > 1}
          <div class="face-head">
            <h3><bdi>{face.name}</bdi></h3>
            {#if face.cost}
              <ManaCost cost={face.cost} />
            {/if}
          </div>
          <p class="type">{shown(face.type)}</p>
        {/if}
        {#if face.text}
          <div class="rules">
            {#each face.text.split('\n') as line, at (at)}
              <p dir="auto"><ManaCost cost={line} /></p>
            {/each}
          </div>
        {:else}
          <p class="small">{t('card.noText')}</p>
        {/if}
      </div>
    {/each}
  </Panel>

  {#snippet side()}
    <Panel title={t('card.details')} flush>
      <dl class="facts">
        {#each data.columns as column (column.label)}
          <dt>{t(column.label)}</dt>
          <dd>
            {#if typeof column.value === 'string'}
              <ManaCost cost={column.value} />
            {:else}
              {shown(column.value)}
            {/if}
          </dd>
        {/each}
      </dl>
    </Panel>

    <Panel title={t('card.legality')} flush>
      {#if data.legalities.length}
        <ul class="legality">
          {#each data.legalities as legality (legality.format + legality.market)}
            {@const status = statuses[legality.status]}
            <li>
              <span class="format">
                <span>{legality.format}</span>
                {#if markets}
                  <span class="market">
                    {t('card.market', {market: legality.market})}
                  </span>
                {/if}
              </span>
              <Badge tone={status?.tone}>
                {status ? t(status.words) : legality.status}
              </Badge>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="none small">{t('card.noLegality')}</p>
      {/if}
    </Panel>
  {/snippet}

  {#snippet more()}
    <Panel title={t('card.printings')} id="printings" flush>
      <Scrolling labelledby="printings">
        <table>
          <thead>
            <tr>
              <th scope="col">{t('card.set')}</th>
              <th scope="col">{t('card.number')}</th>
              <th scope="col">{t('card.rarity')}</th>
              <th scope="col">{t('card.lang')}</th>
              <th scope="col">{t('card.finishes')}</th>
              {#each Object.values(game.printings.columns) as label (label)}
                <th scope="col">{t(label)}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each data.printings as printing (printing.product_id)}
              <tr>
                <th scope="row">
                  {#if printing.set_id}
                    <a
                      class="set"
                      href={resolve('/[game=game]/set/[set]', {
                        game: params.game,
                        set: printing.set_id,
                      })}
                    >
                      <SetCode code={printing.set ?? ''} />
                      <bdi>{printing.set_name}</bdi>
                    </a>
                  {:else}
                    {t('value.unknown')}
                  {/if}
                </th>
                <td>{printing.number}</td>
                <td>{rarityName(printing.rarity)}</td>
                <td>{shown(printing.lang)}</td>
                <td>{finishName(printing.finishes)}</td>
                {#each printing.own as value, at (at)}
                  <td>{shown(value)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
    </Panel>

    {#if data.rulings.length}
      <Panel title={t('card.rulings')}>
        <ul class="rulings">
          {#each data.rulings as ruling (ruling.date + ruling.text)}
            <li>
              <time class="small" datetime={ruling.date}>
                {t('card.ruled', {date: new Date(ruling.date)})}
              </time>
              <p class="written" dir="auto">{ruling.text}</p>
            </li>
          {/each}
        </ul>
      </Panel>
    {/if}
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

  .cost {
    margin-inline-end: var(--space-1);
    font-size: var(--size-lead);
  }

  /* The rules read like a card's text box: a little larger than the page, each ability its own paragraph. */
  .face + .face {
    margin-block-start: var(--space-3);
    padding-block-start: var(--space-3);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .face-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-1);
  }

  .face-head h3 {
    margin: 0;
    font-size: var(--size-lead);
  }

  .type {
    margin-block: var(--space-0-5) var(--space-1-5);
    color: var(--color-text-muted);
    font-weight: 600;
  }

  .rules {
    padding: var(--space-2) var(--space-3);
    border-inline-start: 0.1875rem solid var(--color-tint-strong);
    border-radius: var(--radius-small);
    background: var(--color-shade);
    font-size: var(--size-lead);
    line-height: var(--leading-text);
  }

  .rules p {
    max-inline-size: var(--measure);
    margin-block-end: var(--space-1);
  }

  .rules p:last-child {
    margin-block-end: 0;
  }

  .facts {
    gap: var(--space-1) var(--space-3);
    padding: var(--space-2);
  }

  .facts dt {
    line-height: var(--leading-text);
  }

  /* The formats form a grid of small cells, each a format's name over its status. */
  .legality {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 9rem), 1fr));
    gap: 0.0625rem;
    max-inline-size: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
    border-radius: 0 0 var(--radius) var(--radius);
    background: var(--color-line);
    list-style: none;
  }

  .legality li {
    display: flex;
    flex-direction: column;
    align-items: start;
    gap: var(--space-0-5);
    margin: 0;
    padding: var(--space-1) var(--space-1-5);
    background: var(--color-surface);
  }

  .format {
    font-size: var(--size-small);
    font-weight: 600;
    line-height: var(--leading-dense);
  }

  .market {
    color: var(--color-text-muted);
    font-weight: 400;
  }

  .none {
    margin: 0;
    padding: var(--space-2);
  }

  .set {
    display: inline-flex;
    white-space: nowrap;
    align-items: baseline;
    gap: var(--space-1);
    font-weight: 500;
  }

  .rulings {
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .rulings li + li {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .rulings time {
    display: block;
  }

  .rulings p {
    margin: 0;
  }
</style>
