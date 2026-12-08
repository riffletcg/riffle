<!-- The collection files imported on any of the person's devices: each one's file, layout, time, and rows by what became of them, with buttons that undo it or match its unsettled rows again, and each row as a table, where a row that fits several cards waits for a choice of one, and a matched row whose set and number fit several printings may have its printing changed. -->
<script lang="ts">
  import {
    countsOf,
    type Fit,
    type ImportRecord,
    type ImportRowRecord,
  } from '#lib/collection.ts';
  import type {Problem} from '#lib/problems.ts';
  import type {Shown} from '#lib/saved.ts';
  import {coreText, list, number, t} from '#lib/words.ts';
  import Panel from '../Panel.svelte';
  import Refusal from '../Refusal.svelte';
  import Scrolling from '../Scrolling.svelte';
  import Status from '../play/Status.svelte';
  import ChoosePrinting from './ChoosePrinting.svelte';
  import ImportCounts, {statusTones} from './ImportCounts.svelte';
  import {printingName} from './printing.ts';

  interface Props {
    imports: Array<Shown<ImportRecord>>;
    rows: Array<Shown<ImportRowRecord>>;
    /** Why the last undo or rerun was refused, and of which import. */
    refused?: {id: string; problem: Problem};
    onundo: (id: string) => void;
    onrerun: (id: string, game: string) => void;
    /** The cards and printings each row a person may choose for could be, by the row's id. */
    fits: Record<string, Fit[]>;
    /** Matches a row that fits several cards to the one chosen, or a matched row to the printing chosen. */
    onchoose: (row: ImportRowRecord, game: string, fit: Fit) => void;
  }

  const {imports, rows, refused, onundo, onrerun, fits, onchoose}: Props =
    $props();

  // The newest import comes first, each with its rows in the file's order.
  const shown = $derived(
    imports
      .toSorted((a, b) =>
        b.record.imported_at.localeCompare(a.record.imported_at),
      )
      .map(each => {
        const own = rows
          .filter(row => row.record.import_id === each.id)
          .toSorted((a, b) => a.record.row - b.record.row);
        return {
          ...each,
          own,
          counts: countsOf(own.map(row => row.record)),
        };
      }),
  );

  /** The printing a row's copies are held as, or else what the row named, as a reader names it; unknown where it could not be read. */
  const named = (row: ImportRowRecord) => {
    const holding = row.holding ?? row.raw?.holding;
    return holding ? printingName(holding.printing) : t('value.unknown');
  };

  /** What a person may choose for a row: another card or printing than the one it is matched to. */
  const choicesFor = (row: ImportRowRecord, offered: Fit[] = []) =>
    offered.filter(fit => fit.product_id !== row.product_id);
</script>

<Panel title={t('collection.imports.heading')} id="imports">
  {#each shown as each (each.id)}
    {@const record = each.record}
    {@const heading = `import-${each.id}`}
    <section aria-labelledby={heading} class="import">
      <h3 id={heading}>
        <bdi>{record.file_name ?? t('collection.imports.unnamed')}</bdi>
      </h3>
      <dl>
        <dt>{t('collection.imports.layout')}</dt>
        <dd>{record.layout}</dd>
        <dt>{t('collection.imports.at')}</dt>
        <dd>
          {t('collection.imports.time', {at: new Date(record.imported_at)})}
        </dd>
        {#if record.rerun_at}
          <dt>{t('collection.imports.rerunAt')}</dt>
          <dd>
            {t('collection.imports.time', {at: new Date(record.rerun_at)})}
          </dd>
        {/if}
        {#if record.undone_at}
          <dt>{t('collection.imports.undoneAt')}</dt>
          <dd>
            {t('collection.imports.time', {at: new Date(record.undone_at)})}
          </dd>
        {/if}
        <dt>{t('collection.imports.rows')}</dt>
        <dd>
          <ImportCounts counts={each.counts} />
        </dd>
      </dl>
      {#each record.problems ?? [] as problem, at (at)}
        <p class="small">{coreText(problem.code, problem.params)}</p>
      {/each}
      {#if refused?.id === each.id}
        <Refusal problem={refused.problem} />
      {/if}
      {#if !record.undone_at}
        <p class="actions">
          <button
            type="button"
            class="quiet"
            aria-describedby={heading}
            onclick={() => onundo(each.id)}
          >
            {t('collection.imports.undo')}
          </button>
          <button
            type="button"
            class="quiet"
            aria-describedby={heading}
            disabled={!(each.counts.ambiguous + each.counts.unmatched)}
            onclick={() => onrerun(each.id, record.game)}
          >
            {t('collection.imports.rerun')}
          </button>
        </p>
      {/if}
      <details>
        <summary id="{heading}-rows">
          {t('collection.imports.show', {count: each.own.length})}
        </summary>
        <Scrolling labelledby="{heading}-rows">
          <table>
            <thead>
              <tr>
                <th scope="col" class="number">
                  {t('collection.imports.line')}
                </th>
                <th scope="col">{t('set.card')}</th>
                <th scope="col" class="number">{t('collection.quantity')}</th>
                <th scope="col">{t('collection.imports.status')}</th>
              </tr>
            </thead>
            <tbody>
              {#each each.own as shownRow (shownRow.id)}
                {@const row = shownRow.record}
                {@const choices = record.undone_at
                  ? []
                  : choicesFor(row, fits[shownRow.id])}
                {@const correcting = row.status === 'matched'}
                <tr>
                  <td class="number">{number(row.row)}</td>
                  <th scope="row"><bdi>{named(row)}</bdi></th>
                  <td class="number">
                    {row.raw ? number(row.raw.quantity) : ''}
                  </td>
                  <td>
                    <Status tone={statusTones[row.status]}>
                      {t('collection.imports.status.name', {
                        status: row.status,
                      })}
                    </Status>
                    {#if choices.length}
                      <ChoosePrinting
                        id="fit-{shownRow.id}"
                        label={correcting
                          ? t('collection.choose.label', {line: row.row})
                          : t('collection.imports.choose.label', {
                              line: row.row,
                            })}
                        button={correcting
                          ? t('collection.move.button')
                          : t('collection.imports.choose')}
                        fits={choices}
                        onchoose={fit => onchoose(row, record.game, fit)}
                      />
                    {:else if row.status === 'ambiguous' && row.alternatives?.length}
                      <p class="small">
                        {t('collection.imports.fits', {
                          names: list(row.alternatives.map(each => each.name)),
                        })}
                      </p>
                    {/if}
                    {#each row.problems ?? [] as problem, at (at)}
                      <p class="small">
                        {coreText(problem.code, problem.params)}
                      </p>
                    {/each}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </Scrolling>
      </details>
    </section>
  {:else}
    <p class="small">{t('collection.imports.none')}</p>
  {/each}
</Panel>

<style>
  .import + .import {
    margin-block-start: var(--space-3);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  h3 {
    margin-block-start: 0;
  }

  .actions {
    display: flex;
    gap: var(--space-1);
  }

  p {
    margin-block: var(--space-0-5);
  }
</style>
