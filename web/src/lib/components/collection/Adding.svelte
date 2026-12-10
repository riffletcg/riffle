<!-- Cards brought into the collection: written as list text, or read from a file, with what each line matched and a choice of printing for a line that fits several; a collection file is shown as it would be imported before it is. -->
<script lang="ts">
  import {
    readingOf,
    type Choice,
    type Matched,
    type Reading,
  } from '#lib/collection.ts';
  import {games, type Game} from '#lib/games.ts';
  import type {Problem} from '#lib/problems.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {Imported} from 'riffle-core';
  import Callout from '../Callout.svelte';
  import Panel from '../Panel.svelte';
  import Refusal from '../Refusal.svelte';
  import Status from '../play/Status.svelte';
  import ChoosePrinting from './ChoosePrinting.svelte';
  import ImportCounts from './ImportCounts.svelte';
  import {printingName} from './printing.ts';

  interface Props {
    /** Whether cards can be matched yet: the page has a search release to match them in. */
    ready: boolean;
    /** Why the last cards brought in were not saved, if they were not. */
    refused?: Problem;
    /**
     * Brings in one game's cards from text, and answers with what each line
     * matched, or nothing when none was saved.
     */
    onbring: (
      game: Game,
      text: string,
      how: Reading | 'hand',
    ) => Promise<Matched[] | undefined>;
    /**
     * Reads a collection file as importing it into the local database would,
     * where there is one, with the currency of its prices where the file
     * names none, keeping nothing, and answers with what its rows would
     * become, or nothing when it was refused.
     */
    onpreview?: (
      game: Game,
      text: string,
      currency?: string,
    ) => Promise<Imported | undefined>;
    /** Imports a collection file as it was read before, and answers with what its rows became, or nothing when it was refused. */
    onimport: (
      game: Game,
      text: string,
      name: string,
      currency?: string,
    ) => Promise<Imported | undefined>;
    /** Adds a line's copies as the printing chosen for it, and says whether they were saved. */
    onchoose: (choice: Choice) => Promise<boolean>;
  }

  const {ready, refused, onbring, onpreview, onimport, onchoose}: Props =
    $props();

  let game = $state<Game>('mtg');
  let adding = $state('');
  let currency = $state('');
  let report = $state<Matched[]>();
  let imported = $state<{file: string; result: Imported}>();
  // A collection file read as it would be imported, waiting for the person to import it.
  let previewed = $state<{
    game: Game;
    file: string;
    text: string;
    currency?: string;
    result: Imported;
  }>();
  // The file last chosen, when it could not be read as anything the core reads.
  let unreadable = $state<string>();

  async function add(event: SubmitEvent) {
    event.preventDefault();
    unreadable = imported = previewed = undefined;
    report = await onbring(game, adding, 'hand');
    if (report?.every(line => line.status === 'matched')) {
      adding = '';
    }
  }

  /** Reads a collection file as it would be imported, with the currency named now. */
  async function preview(chosen: Game, file: string, text: string) {
    const named = currency.trim() || undefined;
    const result = await onpreview!(chosen, text, named);
    previewed = result && {
      game: chosen,
      file,
      text,
      currency: named,
      result,
    };
  }

  async function readFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) {
      const text = await file.text();
      const how = readingOf(file.name, text);
      unreadable = how ? undefined : file.name;
      report = imported = previewed = undefined;
      if (how === 'collection' && onpreview) {
        await preview(game, file.name, text);
      } else if (how) {
        report = await onbring(game, text, how);
      }
      // The same file can be chosen again, after the catalog is corrected.
      input.value = '';
    }
  }

  /** Reads the file waiting to be imported again, in the currency named now. */
  async function renamed() {
    if (previewed) {
      await preview(previewed.game, previewed.file, previewed.text);
    }
  }

  async function importPreviewed() {
    if (previewed) {
      const {game: chosen, file, text, currency: named} = previewed;
      const result = await onimport(chosen, text, file, named);
      previewed = undefined;
      imported = result && {file, result};
    }
  }

  async function choose(line: Matched, choice: Choice) {
    if (report && (await onchoose(choice))) {
      report = report.map(each =>
        each.line === line.line
          ? {
              ...each,
              status: 'matched',
              product_id: choice.product_id,
              printing: choice.printing,
              choices: undefined,
            }
          : each,
      );
    }
  }
</script>

<Panel title={t('collection.add.heading')} id="add">
  <form aria-labelledby="add" onsubmit={add}>
    <label for="game">{t('collection.game')}</label>
    <select id="game" bind:value={game}>
      {#each Object.keys(games) as each (each)}
        <option value={each}>{t(games[each as Game].name)}</option>
      {/each}
    </select>
    <label for="cards">{t('collection.add.label')}</label>
    <p id="cards-help" class="small">{t('collection.add.help')}</p>
    <textarea
      id="cards"
      aria-describedby="cards-help"
      bind:value={adding}
      required></textarea>
    <button disabled={!ready}>{t('collection.add.button')}</button>
  </form>

  <div class="import">
    {#if onpreview}
      <label for="import-currency">{t('collection.import.currency')}</label>
      <input
        id="import-currency"
        type="text"
        autocapitalize="characters"
        pattern={'[A-Z][A-Z0-9_]{1,11}'}
        aria-describedby="import-currency-help"
        bind:value={currency}
        onchange={renamed}
      />
      <p id="import-currency-help" class="small">
        {t('collection.import.currencyHelp')}
      </p>
    {/if}
    <label for="import">{t('collection.import')}</label>
    <p id="import-help" class="small">{t('collection.import.help')}</p>
    <input
      id="import"
      type="file"
      accept=".csv,.txt,text/csv,text/plain"
      aria-describedby="import-help"
      disabled={!ready}
      onchange={readFile}
    />
  </div>

  {#if unreadable}
    <Callout tone="warning" role="alert">
      <p>{t('collection.unreadable', {file: unreadable})}</p>
    </Callout>
  {/if}
  {#if refused}
    <Refusal problem={refused} />
    <p>{t('collection.notSaved')}</p>
  {/if}
  {#if previewed}
    {@const result = previewed.result}
    <section class="preview" aria-labelledby="preview">
      <h3 id="preview">
        {t('collection.preview.heading', {file: previewed.file})}
      </h3>
      <p>{t('collection.preview.explain')}</p>
      <dl>
        <dt>{t('collection.imports.layout')}</dt>
        <dd>{result.layout}</dd>
        <dt>{t('collection.imports.rows')}</dt>
        <dd><ImportCounts counts={result} /></dd>
      </dl>
      {#if result.skipped_empty}
        <p class="small">
          {t('collection.preview.skipped', {count: result.skipped_empty})}
        </p>
      {/if}
      {#each result.warnings ?? [] as warning, at (at)}
        <p class="small">{coreText(warning.code, warning.params)}</p>
      {/each}
      <p class="actions">
        <button type="button" onclick={importPreviewed}>
          {t('collection.preview.import', {copies: result.copies})}
        </button>
        <button
          type="button"
          class="quiet"
          onclick={() => (previewed = undefined)}
        >
          {t('collection.preview.cancel')}
        </button>
      </p>
    </section>
  {/if}
  {#if imported}
    <p>
      <Status tone={imported.result.matched ? 'good' : 'bad'}>
        {t('collection.importedFile', {
          file: imported.file,
          matched: imported.result.matched,
          copies: imported.result.copies,
          unsettled:
            imported.result.ambiguous +
            imported.result.unmatched +
            imported.result.unreadable +
            imported.result.other_game,
        })}
      </Status>
    </p>
  {/if}
  {#if report}
    <h3 id="report">{t('collection.report')}</h3>
    <ul aria-labelledby="report" class="report">
      {#each report as line (line.line)}
        <li>
          <Status
            tone={line.status === 'matched'
              ? 'good'
              : line.status === 'choose'
                ? 'warning'
                : 'bad'}
          >
            {t('collection.line', {
              line: line.line,
              text: line.text,
              status: line.status,
              printing: line.printing ? printingName(line.printing) : '',
            })}
          </Status>
          {#if line.status === 'choose' && line.choices?.length}
            {#each line.problems ?? [] as problem, at (at)}
              <p class="small">{coreText(problem.code, problem.params)}</p>
            {/each}
            <ChoosePrinting
              id="choice-{line.line}"
              label={t('collection.choose.label', {line: line.line})}
              button={t('collection.choose.add')}
              fits={line.choices}
              onchoose={choice => void choose(line, choice)}
            />
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</Panel>

<style>
  textarea {
    min-block-size: 8rem;
  }

  .import {
    margin-block-start: var(--space-3);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .import input[type='file'] {
    margin: 0;
  }

  .preview .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .report {
    padding: 0;
    list-style: none;
  }
</style>
