<script lang="ts">
  import {onMount} from 'svelte';
  import {SvelteMap} from 'svelte/reactivity';
  import Callout from '#lib/components/Callout.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {
    askCollection,
    newLot,
    newLotId,
    type Printing,
  } from '#lib/collection.ts';
  import {askCore, workers} from '#lib/core.ts';
  import {download} from '#lib/download.ts';
  import {games} from '#lib/games.ts';
  import {
    answer,
    decided,
    methodLimits,
    offered,
    photoPicture,
    pictureKind,
    printedLines,
    readsText,
    reasons,
    scanPhoto,
    type Card,
  } from '#lib/photos.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {Condition, ScanMode} from 'riffle-core';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  // Whether the page has asked the core's worker what it can read.
  let ready = $state(false);
  let method = $state<string>();
  let kind = $state<'file' | 'pixels'>();
  let text = $state(false);
  let mode = $state<ScanMode>('ask');
  let foil = $state(false);
  let condition = $state('near_mint');
  let cards = $state<Card[]>([]);
  let announced = $state('');

  // Each printing the core offered, once the worker has named it.
  const printings = new SvelteMap<string, Printing>();

  const indexed = $derived(method !== undefined);
  const readable = $derived(kind !== undefined);
  const limit = $derived(method ? methodLimits[method] : undefined);
  const describe = (product?: string) =>
    product ? (printings.get(product)?.name ?? product) : '';

  onMount(async () => {
    // The core reads photos in its worker alone, where the index is kept.
    if (workers && data.recognition) {
      const response = await fetch(
        `/data/recognition/${data.recognition}/${params.game}.index`,
      );
      if (response.ok) {
        const info = await askCore(
          'load_index',
          params.game,
          new Uint8Array(await response.arrayBuffer()),
        );
        method = info.problems?.length ? undefined : info.model_version;
      }
    }
    if (method) {
      kind = await pictureKind(askCore, method);
    }
    // The game's printings are read now, so no request leaves once a photo is chosen.
    if (workers && data.search) {
      await askCollection('printings', data.search, [], [params.game]);
    }
    text = readsText();
    ready = true;
  });

  /** Names the printings the core offered that the page has not named yet. */
  async function nameAll(products: string[]) {
    const unnamed = products.filter(product => !printings.has(product));
    if (data.search && unnamed.length) {
      const found = await askCollection('printings', data.search, unnamed, [
        params.game,
      ]);
      for (const [product, printing] of Object.entries(found)) {
        printings.set(product, printing);
      }
    }
  }

  async function read(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    for (const file of input.files ?? []) {
      const {reading, scan} = await scanPhoto(
        askCore,
        params.game,
        kind === 'pixels'
          ? await photoPicture(file)
          : new Uint8Array(await file.arrayBuffer()),
        await printedLines(file),
        {mode, candidates: 3},
      );
      if (scan) {
        const card = decided(
          file.name,
          scan,
          reading.reader ?? '',
          {foil, condition},
          newLotId(),
        );
        await nameAll([
          ...(card.product_id ? [card.product_id] : []),
          ...offered(scan).map(candidate => candidate.product_id),
        ]);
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

  async function save() {
    const lots = cards.flatMap(card => {
      const printing = card.product_id && printings.get(card.product_id);
      return printing
        ? [
            {
              id: card.lot,
              quantity: 1,
              record: newLot(
                card.lot,
                {
                  printing,
                  finish: card.foil ? 'foil' : 'normal',
                  condition: card.condition as Condition,
                },
                card.product_id!,
                'scan_session',
              ),
            },
          ]
        : [];
    });
    const file = await askCollection('collectionFile', lots);
    download(file, 'collection.csv', 'text/csv');
  }
</script>

<Head
  title={t('layout.title', {page: t('photos.title', {game: name})})}
  description={t('photos.description', {game: name})}
/>

<PageHeader
  eyebrow={name}
  title={t('photos.title', {game: name})}
  subtitle={t('photos.private')}
/>
<noscript>
  <Callout tone="warning" compact><p>{t('photos.needsScripts')}</p></Callout>
</noscript>

<Panel title={t('photos.settings')}>
  <form class="session" onsubmit={event => event.preventDefault()}>
    <div class="options">
      <fieldset>
        <legend>{t('photos.mode')}</legend>
        <div class="choices">
          <label>
            <input type="radio" value="ask" bind:group={mode} />
            {t('photos.mode.ask')}
          </label>
          <label>
            <input type="radio" value="first_match" bind:group={mode} />
            {t('photos.mode.first')}
          </label>
        </div>
      </fieldset>
      <div>
        <label for="condition">{t('photos.condition')}</label>
        <select id="condition" bind:value={condition}>
          <option value="near_mint">{t('photos.condition.nm')}</option>
          <option value="lightly_played">{t('photos.condition.lp')}</option>
          <option value="moderately_played">
            {t('photos.condition.mp')}
          </option>
          <option value="heavily_played">{t('photos.condition.hp')}</option>
        </select>
      </div>
      <label>
        <input type="checkbox" bind:checked={foil} />
        {t('photos.foil')}
      </label>
    </div>
    <label for="photos">{t('photos.choose')}</label>
    <input
      id="photos"
      type="file"
      accept="image/*"
      multiple
      disabled={!readable}
      onchange={read}
    />
    <!-- What this browser and the release allow is said below the field it limits, so the page above it does not move. -->
    <div class="status" role="status">
      {#if ready}
        {#if !workers}
          <Callout tone="warning" compact>
            <p>{t('photos.noWorker')}</p>
          </Callout>
        {:else if !indexed}
          <Callout tone="warning" compact>
            <p>{t('photos.noIndex', {game: name})}</p>
          </Callout>
        {:else if !readable}
          <Callout tone="warning" compact>
            <p>{t('photos.cannotRead', {game: name})}</p>
          </Callout>
        {:else}
          {#if limit}
            <Callout tone="info" compact>
              <p>{t(limit, {game: name})}</p>
            </Callout>
          {/if}
          {#if !text}
            <Callout tone="info" compact>
              <p>{t('photos.noTextReader')}</p>
            </Callout>
          {/if}
        {/if}
      {/if}
    </div>
  </form>
</Panel>

<p class="visually-hidden" aria-live="polite">{announced}</p>

{#if cards.length}
  <Panel title={t('photos.cards', {count: cards.length})} flush>
    {#snippet actions()}
      <button type="button" onclick={save}>
        <Icon name="collection" size={18} />
        {t('photos.download')}
      </button>
    {/snippet}
    <ol class="cards">
      {#each cards as card, at (at)}
        <li>
          {#if card.scan.outcome === 'ask' && card.decided_by === 'auto'}
            <span class="mark tone-info"><Icon name="info" /></span>
            <fieldset>
              <legend>
                {t('photos.which', {
                  file: card.name,
                  reason: t(reasons[card.scan.reason ?? 'thin_margin']),
                })}
              </legend>
              <div class="candidates">
                {#each offered(card.scan) as candidate (candidate.product_id)}
                  <button
                    type="button"
                    class="quiet"
                    onclick={() => choose(at, candidate.product_id)}
                  >
                    {t('photos.candidate', {
                      name: describe(candidate.product_id),
                      printing: [
                        candidate.printed_code,
                        candidate.printed_number,
                      ]
                        .filter(Boolean)
                        .join(' '),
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
              </div>
            </fieldset>
          {:else if card.product_id}
            <span class="mark tone-good"><Icon name="check" /></span>
            <span class="said">
              {t('photos.card', {
                file: card.name,
                name: describe(card.product_id),
                by: card.decided_by,
              })}
            </span>
            <label>
              <input type="checkbox" bind:checked={cards[at].foil} />
              {t('photos.foil.card')}
            </label>
          {:else}
            <span class="mark tone-bad"><Icon name="close" /></span>
            <span class="said">
              {t('photos.refused', {
                file: card.name,
                reason: t(reasons[card.scan.reason ?? 'no_match']),
              })}
            </span>
          {/if}
        </li>
      {/each}
    </ol>
  </Panel>
{/if}

<style>
  .status > :global(:last-child) {
    margin-block-end: 0;
  }

  .options {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-1) var(--space-4);
    margin-block-end: var(--space-2);
  }

  .options fieldset,
  .options select {
    margin: 0;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-3);
  }

  input[type='file'] {
    max-inline-size: none;
    margin: 0;
  }

  .cards {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .cards li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-1-5);
    margin: 0;
    padding: var(--space-1) var(--space-2);
  }

  .cards li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 2rem;
    block-size: 2rem;
    border-radius: var(--radius-pill);
    background: var(--tint);
    color: var(--ink);
  }

  .said {
    flex: 1 1 14rem;
  }

  .cards fieldset {
    flex: 1 1 18rem;
    margin: 0;
  }

  .cards legend {
    font-size: var(--size-text);
    font-weight: 500;
  }

  .candidates {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }
</style>
