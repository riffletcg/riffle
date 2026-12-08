<!-- One round's tables: who plays whom, and each result once it is recorded. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {recorded, type RoundTable, type Who} from '#lib/events.ts';
  import {number as written, t} from '#lib/words.ts';

  interface Props {
    /** The round, from one. */
    number: number;
    tables: RoundTable[];
    who: Who;
  }

  const {number, tables, who}: Props = $props();
  const id = $derived(`round-${number}`);

  const result = (table: RoundTable) =>
    !table.second_id
      ? t('events.bye')
      : !recorded(table)
        ? t('events.noResult')
        : t('events.result', {
            first: table.first_wins ?? 0,
            second: table.second_wins ?? 0,
            draws: table.draws ?? 0,
          });
</script>

<Panel title={t('events.round', {round: number})} {id} flush>
  <Scrolling labelledby={id}>
    <table aria-labelledby={id}>
      <thead>
        <tr>
          <th scope="col" class="number">{t('events.tableNo')}</th>
          <th scope="col">{t('events.first')}</th>
          <th scope="col">{t('events.second')}</th>
          <th scope="col">{t('events.resultHeading')}</th>
        </tr>
      </thead>
      <tbody>
        {#each tables as table (table.table_no)}
          <tr>
            <th scope="row" class="number">{written(table.table_no)}</th>
            <td>{who(table.first_id)}</td>
            <td class:muted={!table.second_id}>
              {table.second_id ? who(table.second_id) : t('events.bye')}
            </td>
            <td class:muted={table.second_id && !recorded(table)}>
              {result(table)}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</Panel>

<style>
  .muted {
    color: var(--color-text-muted);
  }
</style>
