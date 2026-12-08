<!-- A form for each table of the round being played whose result the reader may record. The result recorded is each field's default, so what the reader types, even before the page's scripts start, is never overwritten. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import type {RoundTable, Who} from '#lib/events.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    tables: RoundTable[];
    who: Who;
  }

  const {tables, who}: Props = $props();

  // The games each player won and the games drawn, each counted in its own field.
  const counts = (table: RoundTable) => [
    {
      name: 'first',
      label: t('events.wonBy', {who: who(table.first_id, 'inside')}),
      value: table.first_wins,
    },
    {
      name: 'second',
      label: t('events.wonBy', {who: who(table.second_id, 'inside')}),
      value: table.second_wins,
    },
    {name: 'draws', label: t('events.draws'), value: table.draws},
  ];
</script>

<Panel title={t('events.report')}>
  {#each tables as table (table.table_no)}
    <form method="post" action="?/report" class="result">
      <fieldset>
        <legend>
          {t('events.table', {
            table: table.table_no,
            first: who(table.first_id, 'inside'),
            second: who(table.second_id, 'inside'),
          })}
        </legend>
        <input type="hidden" name="round" value={table.round} />
        <input type="hidden" name="table" value={table.table_no} />
        <Fields>
          {#each counts(table) as count (count.name)}
            <div>
              <label for="{count.name}-{table.table_no}">{count.label}</label>
              <input
                id="{count.name}-{table.table_no}"
                name={count.name}
                type="number"
                min="0"
                required
                defaultValue={count.value ?? 0}
              />
            </div>
          {/each}
        </Fields>
        <button>{t('events.record')}</button>
      </fieldset>
    </form>
  {/each}
</Panel>

<style>
  .result + .result {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  fieldset {
    margin: 0;
  }

  legend {
    font-size: var(--size-text);
    font-weight: 650;
  }
</style>
