<script lang="ts">
  import {onMount} from 'svelte';
  import Head from '#lib/components/Head.svelte';
  import {loadSearchData, type SearchData} from '#lib/catalog.ts';
  import {toCsv} from '#lib/collection.ts';
  import {loadCore, type Core} from '#lib/core.ts';
  import {games} from '#lib/games.ts';
  import {
    answer,
    decided,
    methodLimits,
    offered,
    printedLines,
    readsBy,
    readsText,
    reasons,
    scanPhoto,
    type Card,
  } from '#lib/photos.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {ScanMode} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  let core = $state<Core>();
  let catalog = $state<SearchData>();
  let method = $state<string>();
  let text = $state(false);
  let mode = $state<ScanMode>('ask');
  let foil = $state(false);
  let condition = $state('nm');
  let cards = $state<Card[]>([]);
  let announced = $state('');

  const indexed = $derived(method !== undefined);
  const readable = $derived(core && method ? readsBy(core, method) : false);
  const limit = $derived(method ? methodLimits[method] : undefined);
  const describe = (product?: string) =>
    product && catalog
      ? (catalog.itemNames.get(catalog.itemOf.get(product) ?? '') ?? product)
      : '';

  onMount(async () => {
    const loaded = await loadCore();
    if (data.recognition) {
      const response = await fetch(
        `/data/recognition/${data.recognition}/${params.game}.index`,
      );
      if (response.ok) {
        const info = loaded.load_index(
          params.game,
          new Uint8Array(await response.arrayBuffer()),
        );
        method = info.problems?.length ? undefined : info.model_version;
      }
    }
    if (data.search) {
      catalog = await loadSearchData(params.game, data.search);
    }
    text = readsText();
    core = loaded;
  });

  async function read(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    if (!core) {
      return;
    }
    for (const file of input.files ?? []) {
      const {reading, scan} = scanPhoto(
        core,
        params.game,
        new Uint8Array(await file.arrayBuffer()),
        await printedLines(file),
        {mode, candidates: 3},
      );
      if (scan) {
        const card = decided(file.name, scan, reading.reader ?? '', {
          foil,
          condition,
        });
        cards = [...cards, card];
        announced =
          scan.outcome === 'accept'
            ? t('photos.accepted', {name: describe(card.product_id)})
            : t('photos.asked', {file: file.name});
      } else {
        const [problem] = reading.problems ?? [];
        announced = t('photos.unread', {
          file: file.name,
          reason: problem ? coreText(problem.code, problem.params) : '',
        });
      }
    }
    input.value = '';
  }

  function choose(at: number, product: string | undefined) {
    cards[at] = answer(cards[at], product);
    announced = product
      ? t('photos.accepted', {name: describe(product)})
      : t('photos.skipped');
  }

  function download() {
    const lots = cards.flatMap((card, at) =>
      card.product_id
        ? [
            {
              id: `scan-${at + 1}`,
              quantity: 1,
              record: {
                product_id: card.product_id,
                market: 'paper',
                finish: card.foil ? 'foil' : 'nonfoil',
                condition: card.condition,
                proxy: false,
                source: 'scan_session',
              },
            },
          ]
        : [],
    );
    const link = document.createElement('a');
    link.href = URL.createObjectURL(
      new Blob([toCsv(lots, catalog ? [catalog] : [])], {type: 'text/csv'}),
    );
    link.download = 'collection.csv';
    link.click();
    URL.revokeObjectURL(link.href);
  }
</script>

<Head
  title={t('layout.title', {page: t('photos.title', {game: name})})}
  description={t('photos.description', {game: name})}
/>

<h1>{t('photos.title', {game: name})}</h1>
<p>{t('photos.private')}</p>
<noscript><p>{t('photos.needsScripts')}</p></noscript>

{#if core}
  <div role="status">
    {#if !indexed}
      <p>{t('photos.noIndex', {game: name})}</p>
    {:else if !readable}
      <p>{t('photos.cannotRead', {game: name})}</p>
    {:else}
      {#if limit}
        <p>{t(limit, {game: name})}</p>
      {/if}
      {#if !text}
        <p>{t('photos.noTextReader')}</p>
      {/if}
    {/if}
  </div>
{/if}

<form class="session" onsubmit={event => event.preventDefault()}>
  <fieldset>
    <legend>{t('photos.mode')}</legend>
    <label>
      <input type="radio" value="ask" bind:group={mode} />
      {t('photos.mode.ask')}
    </label>
    <label>
      <input type="radio" value="first_match" bind:group={mode} />
      {t('photos.mode.first')}
    </label>
  </fieldset>
  <label>
    <input type="checkbox" bind:checked={foil} />
    {t('photos.foil')}
  </label>
  <label for="condition">{t('photos.condition')}</label>
  <select id="condition" bind:value={condition}>
    <option value="nm">{t('photos.condition.nm')}</option>
    <option value="lp">{t('photos.condition.lp')}</option>
    <option value="mp">{t('photos.condition.mp')}</option>
    <option value="hp">{t('photos.condition.hp')}</option>
  </select>
  <label for="photos">{t('photos.choose')}</label>
  <input
    id="photos"
    type="file"
    accept="image/*"
    multiple
    disabled={!readable}
    onchange={read}
  />
</form>

<p class="visually-hidden" aria-live="polite">{announced}</p>

{#if cards.length}
  <h2>{t('photos.cards', {count: cards.length})}</h2>
  <ol>
    {#each cards as card, at (at)}
      <li>
        {#if card.scan.outcome === 'ask' && card.decided_by === 'auto'}
          <fieldset>
            <legend>
              {t('photos.which', {
                file: card.name,
                reason: t(reasons[card.scan.reason ?? 'thin_margin']),
              })}
            </legend>
            {#each offered(card.scan) as candidate (candidate.product_id)}
              <button
                type="button"
                class="quiet"
                onclick={() => choose(at, candidate.product_id)}
              >
                {t('photos.candidate', {
                  name: describe(candidate.product_id),
                  code: candidate.printed_code ?? '',
                  number: candidate.printed_number ?? '',
                })}
              </button>
            {/each}
            <button
              type="button"
              class="quiet"
              onclick={() => choose(at, undefined)}
            >
              {t('photos.none')}
            </button>
          </fieldset>
        {:else if card.product_id}
          {t('photos.card', {
            file: card.name,
            name: describe(card.product_id),
            by: card.decided_by,
          })}
          <label>
            <input type="checkbox" bind:checked={cards[at].foil} />
            {t('photos.foil.card')}
          </label>
        {:else}
          {t('photos.refused', {
            file: card.name,
            reason: t(reasons[card.scan.reason ?? 'no_match']),
          })}
        {/if}
      </li>
    {/each}
  </ol>
  <button type="button" onclick={download}>{t('photos.download')}</button>
{/if}

<style>
  fieldset {
    margin: 0 0 var(--space-2);
    border: 0;
    padding: 0;
  }

  legend {
    font-weight: bold;
  }
</style>
