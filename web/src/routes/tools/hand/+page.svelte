<script lang="ts">
  import Stats from '#lib/components/Stats.svelte';
  import {t} from '#lib/words.ts';
  import Calculator from '../Calculator.svelte';
  import {hand, most} from '../calculators.ts';
  import Chances, {chanceText} from '../Chances.svelte';
  import Field from '../Field.svelte';
  import {seenFields} from '../SeenFields.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
  const rows = Array.from({length: most.groups}, (_v, at) => at + 1);
</script>

<Calculator
  calculator={hand}
  served={data}
  title={t('tools.hand.title')}
  description={t('tools.hand.description')}
>
  {#snippet fields(form)}
    {@render seenFields(form)}
    <p class="wide small">{t('tools.hand.groupsNote')}</p>
    {#each rows as row (row)}
      <fieldset class="wide">
        <legend>{t('tools.hand.group', {number: row})}</legend>
        <div class="row">
          <Field
            name="size{row}"
            label={t('tools.hand.size')}
            bind:value={form[`size${row}`]}
          />
          <Field
            name="least{row}"
            label={t('tools.hand.least')}
            bind:value={form[`least${row}`]}
          />
          <Field
            name="most{row}"
            label={t('tools.hand.most')}
            bind:value={form[`most${row}`]}
          />
        </div>
      </fieldset>
    {/each}
  {/snippet}

  {#snippet headline(answer)}
    <Stats
      stats={[
        {
          label: t('tools.seen'),
          value: answer.at.seen,
          note: t('tools.seenNote', {turn: answer.at.turn}),
        },
        {
          label: t('tools.hand.chance'),
          value: chanceText(answer.at.chance.chance),
          note: t('tools.turnName', {turn: answer.at.turn}),
        },
      ]}
    />
  {/snippet}

  {#snippet details(answer)}
    <Chances
      title={t('tools.hand.chart')}
      columns={[t('tools.turnColumn'), t('tools.seen'), t('tools.chance')]}
      rows={answer.turns.map(each => ({
        label: t('tools.turnName', {turn: each.turn}),
        values: [each.seen, each.chance.chance],
      }))}
      charted={1}
    />
  {/snippet}

  {#snippet method()}
    <p>{t('tools.hand.method')}</p>
    <p>{t('tools.seenMethod')}</p>
  {/snippet}
</Calculator>

<style>
  .row {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0 var(--space-2);
  }
</style>
