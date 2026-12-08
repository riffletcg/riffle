<script lang="ts">
  import Stats from '#lib/components/Stats.svelte';
  import {t} from '#lib/words.ts';
  import Calculator from '../Calculator.svelte';
  import {draw} from '../calculators.ts';
  import Chances, {chanceText as chance} from '../Chances.svelte';
  import Field from '../Field.svelte';
  import {seenFields} from '../SeenFields.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
</script>

<Calculator
  calculator={draw}
  served={data}
  title={t('tools.draw.title')}
  description={t('tools.draw.description')}
>
  {#snippet fields(form)}
    {@render seenFields(form)}
    <Field
      name="copies"
      label={t('tools.draw.copies')}
      bind:value={form.copies}
    />
    <Field
      name="wanted"
      label={t('tools.draw.wanted')}
      bind:value={form.wanted}
    />
  {/snippet}

  {#snippet headline(answer)}
    <Stats
      stats={[
        {
          label: t('tools.seen'),
          value: answer.seen,
          note: t('tools.seenNote', {turn: answer.asked.turn}),
        },
        {
          label: t('tools.draw.exactly', {count: answer.asked.wanted}),
          value: chance(answer.odds.exactly),
        },
        {
          label: t('tools.draw.atLeast', {count: answer.asked.wanted}),
          value: chance(answer.odds.at_least),
        },
        {
          label: t('tools.draw.atMost', {count: answer.asked.wanted}),
          value: chance(answer.odds.at_most),
        },
      ]}
    />
  {/snippet}

  {#snippet details(answer)}
    <Chances
      title={t('tools.draw.chart', {seen: answer.seen})}
      columns={[t('tools.draw.count'), t('tools.draw.exactlyColumn')]}
      rows={answer.table.chances.map((exact, count) => ({
        label: t('tools.draw.copiesSeen', {count}),
        values: [exact],
      }))}
      charted={0}
    />
  {/snippet}

  {#snippet method(answer)}
    <p>
      {t('tools.draw.method', {
        deck: answer.asked.deck,
        copies: answer.asked.copies,
        others: answer.asked.deck - answer.asked.copies,
        seen: answer.seen,
      })}
    </p>
    <p>{t('tools.draw.methodAtLeast', {count: answer.asked.wanted})}</p>
  {/snippet}
</Calculator>
