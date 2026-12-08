<!-- A card's page, showing one of its printings: its text and facts, that printing's prices and their history, and every printing, each linked to its own page. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import Badge, {type Tone} from '#lib/components/Badge.svelte';
  import Columns from '#lib/components/cards/Columns.svelte';
  import SetCode from '#lib/components/cards/SetCode.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ManaCost from '#lib/components/ManaCost.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {amount} from '#lib/components/prices/amount.ts';
  import PriceHistory from '#lib/components/prices/PriceHistory.svelte';
  import Prices from '#lib/components/prices/Prices.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games, type Game, type GameShown} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {finishName, ownValue, rarityName, shown, t} from '#lib/words.ts';
  import type {CardPage} from './card.server.ts';

  interface Props {
    data: CardPage;
    game: Game;
    /** Whether the page is the printing's own, rather than the card's. */
    own?: boolean;
  }

  const {data, game, own = false}: Props = $props();
  const shownGame: GameShown = $derived(games[game]);
  // The words that say each of the game's own printing columns' values, in the order they are shown.
  const ownWords = $derived(
    Object.keys(shownGame.printings.columns).map(
      column => shownGame.printings.values?.[column],
    ),
  );
  const statuses: Record<string, {words: MessageKey; tone: Tone}> = {
    legal: {words: 'legality.legal', tone: 'good'},
    not_legal: {words: 'legality.not_legal', tone: 'neutral'},
    banned: {words: 'legality.banned', tone: 'bad'},
    restricted: {words: 'legality.restricted', tone: 'warning'},
  };
  const status = (value: string) =>
    statuses[value] ? t(statuses[value].words) : value;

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
  const languageNames = $derived(
    new Intl.DisplayNames([page.data.messages.locale], {type: 'language'}),
  );
  const language = (tag: string) =>
    tag === 'und' ? t('value.unknown') : (languageNames.of(tag) ?? tag);
  const day = (date: string) => t('set.day', {day: new Date(date)});
  const printing = $derived(data.printing);
  const title = $derived(
    own && printing
      ? t('card.printing.title', {
          name: data.name,
          set: shown(printing.set),
          number: printing.number,
        })
      : data.name,
  );
  const releases = $derived(
    data.market ? [data.release, data.market] : [data.release],
  );
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('card.description', {
    name: data.name,
    game: t(shownGame.name),
  })}
/>

<PageHeader eyebrow={t(shownGame.name)} title={data.name} subtitle={types}>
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
          <!-- Where the release says how the text is spoken, a screen reader hears that instead of each symbol. -->
          <div class="rules" aria-hidden={face.spoken ? 'true' : undefined}>
            {#each face.text.split('\n') as line, at (at)}
              <p dir="auto"><ManaCost cost={line} /></p>
            {/each}
          </div>
          {#if face.spoken}
            <p class="visually-hidden" dir="auto">{face.spoken}</p>
          {/if}
        {:else}
          <p class="small">{t('card.noText')}</p>
        {/if}
      </div>
    {/each}
  </Panel>

  <Panel title={t('prices.title')} id="prices">
    {#if printing}
      <p class="small">
        {t('prices.of', {set: shown(printing.set), number: printing.number})}
      </p>
    {/if}
    <Prices
      id="prices"
      offers={data.offers}
      graded={data.graded}
      craft={data.craft}
      sources={data.sources}
      rates={data.rates}
      convertible={data.convertible}
      currency={data.currency}
    />
  </Panel>

  {#if printing}
    <Panel title={t('prices.history')} id="history">
      <PriceHistory id="history" history={data.history} since={data.since} />
    </Panel>
  {/if}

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

    {#if printing}
      <Panel title={t('card.printing')} flush>
        <dl class="facts">
          <dt>{t('card.set')}</dt>
          <dd>
            {#if printing.set_id}
              <a
                class="set"
                href={resolve('/[game=game]/set/[set]', {
                  game,
                  set: printing.set_id,
                })}
              >
                <SetCode code={printing.set ?? ''} />
                <bdi>{printing.set_name}</bdi>
              </a>
            {:else}
              {t('value.unknown')}
            {/if}
          </dd>
          <dt>{t('card.number')}</dt>
          <dd>{printing.number}</dd>
          <dt>{t('card.rarity')}</dt>
          <dd>{rarityName(printing.rarity)}</dd>
          <dt>{t('card.lang')}</dt>
          <dd>{language(String(printing.lang ?? 'und'))}</dd>
          <dt>{t('card.finishes')}</dt>
          <dd>{finishName(printing.finishes)}</dd>
          {#each Object.values(shownGame.printings.columns) as label, at (label)}
            <dt>{t(label)}</dt>
            <dd>{ownValue(printing.own[at], ownWords[at])}</dd>
          {/each}
        </dl>
        {#if printing.notes.length}
          <div class="notes">
            <h3>{t('card.authenticity')}</h3>
            <ul>
              {#each printing.notes as note, at (at)}
                <li>
                  <strong>
                    {t('card.authenticity.kind', {kind: note.kind})}
                  </strong>
                  <span class="written" dir="auto">{note.text}</span>
                </li>
              {/each}
            </ul>
          </div>
        {/if}
      </Panel>
    {/if}

    <Panel title={t('card.legality')} flush>
      {#if data.legalities.length}
        <ul class="legality">
          {#each data.legalities as legality (legality.format + legality.market)}
            <li>
              <span class="format">
                <span>{legality.format}</span>
                {#if markets}
                  <span class="market">
                    {t('card.market', {market: legality.market})}
                  </span>
                {/if}
              </span>
              <Badge tone={statuses[legality.status]?.tone}>
                {status(legality.status)}
              </Badge>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="none small">{t('card.noLegality')}</p>
      {/if}
    </Panel>

    {#if data.tags.length}
      <Panel title={t('card.tags')}>
        <ul class="tag-list">
          {#each data.tags as tag (tag)}
            <li><Badge>{tag}</Badge></li>
          {/each}
        </ul>
      </Panel>
    {/if}

    {#if data.related.length}
      <Panel title={t('card.related')} flush>
        <dl class="facts">
          {#each data.related as related (related.item + related.relation)}
            <dt>{t('card.relation', {relation: related.relation})}</dt>
            <dd>
              <a
                href={resolve('/[game=game]/card/[item]', {
                  game,
                  item: related.item,
                })}
              >
                <bdi>{related.name}</bdi>
              </a>
            </dd>
          {/each}
        </dl>
      </Panel>
    {/if}

    {#if data.translations.length}
      <Panel title={t('card.translations')} flush>
        <dl class="facts">
          {#each data.translations as translation (translation.lang + translation.name)}
            <dt>
              {language(translation.lang)}
              {#if !translation.official}
                <span class="market">{t('card.translation.unofficial')}</span>
              {/if}
            </dt>
            <dd
              lang={translation.lang === 'und' ? undefined : translation.lang}
            >
              {translation.name}
            </dd>
          {/each}
        </dl>
      </Panel>
    {/if}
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
              {#each Object.values(shownGame.printings.columns) as label (label)}
                <th scope="col">{t(label)}</th>
              {/each}
              {#each data.currencies as currency (currency)}
                <th scope="col" class="number">
                  {t('prices.lowest', {currency})}
                </th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each data.printings as each (each.product_id)}
              {@const current = each.product_id === printing?.product_id}
              <tr class:current>
                <th scope="row">
                  <a
                    class="set"
                    aria-current={current ? 'true' : undefined}
                    href={resolve('/[game=game]/card/[item]/[printing]', {
                      game,
                      item: data.item,
                      printing: each.product_id,
                    })}
                  >
                    <SetCode code={each.set ?? ''} />
                    <bdi>{each.set_name ?? t('value.unknown')}</bdi>
                  </a>
                  {#if current}
                    <span class="market">{t('card.printing.shown')}</span>
                  {/if}
                </th>
                <td>{each.number}</td>
                <td>{rarityName(each.rarity)}</td>
                <td>{shown(each.lang)}</td>
                <td>{finishName(each.finishes)}</td>
                {#each each.own as value, at (at)}
                  <td>{ownValue(value, ownWords[at])}</td>
                {/each}
                {#each data.currencies as currency, at (currency)}
                  <td class="number">{amount(each.lowest[at], currency)}</td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
      {#if data.currencies.length}
        <p class="small note">{t('prices.lowest.about')}</p>
      {/if}
    </Panel>

    {#if data.legalityHistory.length}
      <Panel title={t('card.legalityHistory')} id="legality-history" flush>
        <Scrolling labelledby="legality-history">
          <table>
            <thead>
              <tr>
                <th scope="col">{t('card.format')}</th>
                <th scope="col">{t('card.status')}</th>
                <th scope="col">{t('card.from')}</th>
                <th scope="col">{t('card.until')}</th>
              </tr>
            </thead>
            <tbody>
              {#each data.legalityHistory as format (format.format + format.market)}
                {#each format.changes as change (change.from)}
                  <tr>
                    <th scope="row">
                      {format.format}
                      {#if markets}
                        <span class="market">
                          {t('card.market', {market: format.market})}
                        </span>
                      {/if}
                    </th>
                    <td>{status(change.status)}</td>
                    <td>
                      {day(change.from)}
                      <span class="market">
                        {t('card.basis', {basis: change.basis})}
                      </span>
                    </td>
                    <td>{change.to ? day(change.to) : t('card.now')}</td>
                  </tr>
                {/each}
              {/each}
            </tbody>
          </table>
        </Scrolling>
      </Panel>
    {/if}

    {#if data.textHistory.length}
      <Panel title={t('card.textHistory')}>
        <ul class="history">
          {#each data.textHistory as wording (wording.face + wording.from)}
            <li>
              <p class="small">
                {t('card.textHistory.span', {
                  from: new Date(wording.from),
                  to: new Date(wording.to),
                })}
              </p>
              {#if data.faces.length > 1}
                <h3><bdi>{wording.name}</bdi></h3>
              {/if}
              {#if wording.type}
                <p class="type">{wording.type}</p>
              {/if}
              {#each (wording.text ?? '').split('\n') as line, at (at)}
                <p class="written" dir="auto"><ManaCost cost={line} /></p>
              {/each}
            </li>
          {/each}
        </ul>
      </Panel>
    {/if}

    {#if data.rulings.length}
      <Panel title={t('card.rulings')}>
        <ul class="history">
          {#each data.rulings as ruling (ruling.date + ruling.text)}
            <li>
              <time class="small" datetime={ruling.date}>
                {day(ruling.date)}
              </time>
              <p class="written" dir="auto">{ruling.text}</p>
            </li>
          {/each}
        </ul>
      </Panel>
    {/if}
  {/snippet}
</Columns>

<GameNotice {game} {releases} />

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

  .face-head h3,
  .history h3,
  .notes h3 {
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
    display: block;
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 400;
  }

  .none,
  .note {
    margin: 0;
    padding: var(--space-2);
  }

  .set {
    display: inline-flex;
    align-items: baseline;
    gap: var(--space-1);
    font-weight: 500;
  }

  /* In the table of printings a set keeps to one line; beside the facts it wraps. */
  th .set {
    white-space: nowrap;
  }

  .current > * {
    background: var(--color-tint);
  }

  .tag-list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tag-list li {
    margin: 0;
  }

  .notes {
    padding: 0 var(--space-2) var(--space-2);
  }

  .notes ul {
    margin-block: var(--space-1) 0;
    padding-inline-start: var(--space-2);
  }

  .notes strong {
    display: block;
  }

  .history {
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .history li + li {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .history time {
    display: block;
  }

  .history p {
    margin: 0;
  }
</style>
