<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import {onMount} from 'svelte';
  import Badge from '#lib/components/Badge.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import ManaCost from '#lib/components/ManaCost.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Curve from '#lib/components/lists/Curve.svelte';
  import DeckStats from '#lib/components/lists/DeckStats.svelte';
  import {measures, sideboardSection} from '#lib/deck.ts';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const title = $derived(
    t('deck.title', {
      archetype: data.archetype ?? 'none',
      rank: data.rank ?? 'none',
    }),
  );
  // The sideboard stands apart, beside the deck; every other section is read in order.
  const sideboard = $derived(
    data.sections.find(each => each.section === sideboardSection),
  );
  const sections = $derived(data.sections.filter(each => each !== sideboard));

  // Copying needs the page's script, so the button is offered once it runs.
  let running = $state(false);
  let copied = $state(false);
  let said = $state('');
  onMount(() => (running = true));

  async function copy() {
    try {
      await navigator.clipboard.writeText(data.text);
      copied = true;
      said = t('deck.copiedSaid');
    } catch {
      said = t('deck.notCopied');
    }
  }

  function edit(event: MouseEvent) {
    if (!(event.metaKey || event.ctrlKey || event.shiftKey)) {
      event.preventDefault();
      void goto(resolve('/lists'), {
        state: {list: data.text, game: params.game},
      });
    }
  }
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('deck.description', {game: t(games[params.game].name)})}
/>

<PageHeader eyebrow={t(games[params.game].name)} {title}>
  <div class="facts">
    {#if data.archetype && data.event.format}
      <a
        href={resolve('/[game=game]/archetype/[format]/[archetype]', {
          game: params.game,
          format: encodeURIComponent(data.event.format),
          archetype: encodeURIComponent(data.archetype),
        })}
      >
        <Badge tone="brand"><bdi>{data.archetype}</bdi></Badge>
        <span class="visually-hidden">{t('deck.archetype')}</span>
      </a>
    {:else if data.archetype}
      <Badge tone="brand"><bdi>{data.archetype}</bdi></Badge>
    {/if}
    <Badge>{t('deck.record', data.record)}</Badge>
    {#if data.event.formatName}
      <Badge tone="info"><bdi>{data.event.formatName}</bdi></Badge>
    {/if}
    <a
      class="event"
      href={resolve('/[game=game]/event/[event]', {
        game: params.game,
        event: data.event.id,
      })}
    >
      <Icon name="events" size={16} />
      {#if data.event.name}
        <bdi>{data.event.name}</bdi>
      {:else}
        {t('deck.event')}
      {/if}
    </a>
    {#if data.event.date}
      <span class="small">
        {t('set.day', {day: new Date(data.event.date)})}
      </span>
    {/if}
    {#if data.player}
      <a
        class="event"
        href={resolve('/[game=game]/player/[player]', {
          game: params.game,
          player: data.player,
        })}
      >
        <Icon name="account" size={16} />
        {t('deck.player')}
      </a>
    {/if}
  </div>
  {#snippet actions()}
    {#if running}
      <button type="button" class="quiet" onclick={copy}>
        {#if copied}<Icon name="check" size={18} />{/if}
        {copied ? t('deck.copied') : t('deck.copy')}
      </button>
    {/if}
    <a class="button" href={resolve('/lists')} onclick={edit}>
      <Icon name="lists" size={18} />
      {t('deck.edit')}
    </a>
  {/snippet}
</PageHeader>
<p class="visually-hidden" aria-live="polite">{said}</p>

<DeckStats
  game={params.game}
  summary={data.summary}
  sideboard={sideboard?.count}
/>

<div class="deck">
  <div class="main">
    {#each sections as section (section.section)}
      {@render panel(section)}
    {/each}
  </div>
  <div class="side">
    {#if sideboard}
      {@render panel(sideboard)}
    {/if}
    {#if data.summary.curve.length}
      <Panel title={t('lists.curve')}>
        <Curve
          label={t('lists.curve')}
          field={t(measures[params.game].label)}
          columns={data.summary.curve}
        />
        {#if data.summary.lands}
          <p class="small note">{t('deck.noLands')}</p>
        {/if}
      </Panel>
    {/if}
  </div>
</div>

<Panel title={t('deck.text')} id="as-text" flush>
  <p class="small explain">{t('deck.textExplain')}</p>
  <Scrolling labelledby="as-text"><pre>{data.text}</pre></Scrolling>
</Panel>

<GameNotice game={params.game} releases={data.releases} />

{#snippet panel(section: (typeof data.sections)[number])}
  <Panel title={t('deck.section', {section: section.section})}>
    {#snippet actions()}
      <span class="small">{t('deck.cards', {count: section.count})}</span>
    {/snippet}
    <div class="groups">
      {#each section.groups as group (group.type)}
        <div class="group">
          {#if group.type}
            <h3>
              {t('deck.type', {type: group.type})}
              <span class="count">{group.count}</span>
            </h3>
          {/if}
          <ul class="entries">
            {#each group.lines as line (line.line)}
              <li>
                <span class="count">{line.count}</span>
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
                {#if line.cost}
                  <ManaCost cost={line.cost} />
                {/if}
              </li>
            {/each}
          </ul>
        </div>
      {/each}
    </div>
  </Panel>
{/snippet}

<style>
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
  }

  .event {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
    font-size: var(--size-small);
    font-weight: 600;
  }

  /* On a wide screen the sideboard and the curve stand beside the deck. */
  .deck {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0 var(--space-3);
  }

  @media (width >= 64rem) {
    .deck {
      grid-template-columns: minmax(0, 1fr) 20rem;
      align-items: start;
    }
  }

  .groups {
    columns: 15rem;
    column-gap: var(--space-4);
  }

  .group {
    break-inside: avoid;
    padding-block-end: var(--space-2);
  }

  h3 {
    display: flex;
    justify-content: space-between;
    margin-block: 0 var(--space-0-5);
    padding-block-end: var(--space-0-5);
    border-block-end: 0.0625rem solid var(--color-line);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  .entries {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entries li {
    display: grid;
    grid-template-columns: 1.75rem minmax(0, 1fr) auto;
    align-items: baseline;
    gap: var(--space-1);
    margin: 0;
    padding-block: 0.3125rem;
    font-size: var(--size-small);
  }

  .entries li + li {
    border-block-start: 0.0625rem solid var(--color-sunken);
  }

  .count {
    color: var(--color-text-muted);
    font-variant-numeric: tabular-nums;
    text-align: end;
  }

  .note {
    margin-block: var(--space-1-5) 0;
  }

  .explain {
    margin: 0;
    padding: var(--space-1-5) var(--space-3) 0;
  }
</style>
