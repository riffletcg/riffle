<!-- A list kept before the tab is closed: as written, as the core's JSON, as another program reads lists, as a registration sheet, or as playtest slips to print. -->
<script lang="ts">
  import {askCore} from '#lib/core.ts';
  import {download, pdf} from '#lib/download.ts';
  import type {Game} from '#lib/games.ts';
  import {
    clients,
    inPlay,
    playtestSlips,
    registrationSheet,
    type Kind,
    type Slip,
  } from '#lib/lists.ts';
  import {t} from '#lib/words.ts';
  import type {ListText, ResolvedEntry, Row} from 'riffle-core';
  import type {Snippet} from 'svelte';
  import Panel from '../Panel.svelte';

  interface Props {
    game: Game;
    kind: Kind;
    name: string;
    text: string;
    /** The text as the core reads it. */
    parsed: ListText;
    entries: ResolvedEntry[];
    /** One row for each item, with the fields a slip shows. */
    items: Map<string, Row>;
    /** Called once the list was handed over as a file. */
    onkept: () => void;
    /** More ways to take the list on, such as playtesting it. */
    children?: Snippet;
  }

  const {
    game,
    kind,
    name,
    text,
    parsed,
    entries,
    items,
    onkept,
    children,
  }: Props = $props();

  // The field that holds a card's cost as its card prints it.
  const costs: Record<Game, string> = {mtg: 'mana_cost', fab: 'cost'};

  const base = $derived(name || 'list');
  const written = $derived(
    Object.entries(clients).filter(([, client]) => client.games.includes(game)),
  );

  function keep(content: BlobPart, file: string, type: string) {
    download(content, file, type);
    onkept();
  }

  function sheet() {
    const words = {
      title: t('lists.sheet.title'),
      fields: [
        t('lists.sheet.lastName'),
        t('lists.sheet.firstName'),
        t('lists.sheet.player'),
        t('lists.sheet.event'),
        t('lists.sheet.date'),
        t('lists.sheet.location'),
        t('lists.sheet.deckName'),
        t('lists.sheet.designer'),
      ],
      main: t('lists.sheet.main'),
      sideboard: t('lists.sheet.sideboard'),
      mainTotal: t('lists.sheet.mainTotal'),
      sideboardTotal: t('lists.sheet.sideboardTotal'),
    };
    keep(
      pdf(registrationSheet(parsed, words)),
      `${base}-registration.pdf`,
      'application/pdf',
    );
  }

  function slips() {
    const shown = (value: unknown) =>
      typeof value === 'string' || typeof value === 'number'
        ? String(value)
        : undefined;
    const each: Slip[] = entries
      .filter(({entry}) => inPlay(entry.section))
      .flatMap(({entry, item_id}) => {
        const fields = item_id ? items.get(item_id)?.fields : undefined;
        const slip = {
          name: entry.name,
          cost: shown(fields?.[costs[game]]),
          type: shown(fields?.type),
          text: shown(fields?.text),
        };
        return Array<Slip>(entry.count).fill(slip);
      });
    keep(
      pdf(playtestSlips(each, t('lists.slip.mark'))),
      `${base}-playtest.pdf`,
      'application/pdf',
    );
  }
</script>

<Panel title={t('lists.keep')}>
  <p class="small">{t('lists.keepExplain')}</p>
  <div class="buttons">
    <button
      type="button"
      onclick={() => keep(text, `${base}.txt`, 'text/plain')}
    >
      {t('lists.downloadText')}
    </button>
    <button
      type="button"
      class="quiet"
      onclick={async () =>
        keep(
          await askCore('list_text_to_json', parsed),
          `${base}.json`,
          'application/json',
        )}
    >
      {t('lists.downloadJson')}
    </button>
    {#each written as [id, client] (id)}
      <button
        type="button"
        class="quiet"
        onclick={() =>
          keep(client.write(parsed), `${base}-${client.file}`, 'text/plain')}
      >
        {t(client.words)}
      </button>
    {/each}
    {#if game === 'mtg' && kind === 'deck'}
      <button type="button" class="quiet" onclick={sheet}>
        {t('lists.registration')}
      </button>
    {/if}
    {#if kind !== 'army'}
      <button
        type="button"
        class="quiet"
        aria-describedby="slips-help"
        onclick={slips}
      >
        {t('lists.slips')}
      </button>
    {/if}
    {@render children?.()}
  </div>
  {#if kind !== 'army'}
    <p id="slips-help" class="small">{t('lists.slipsHelp')}</p>
  {/if}
</Panel>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .buttons + p {
    margin-block: var(--space-1-5) 0;
  }
</style>
