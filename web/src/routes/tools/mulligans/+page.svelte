<script lang="ts">
  import Stats from '#lib/components/Stats.svelte';
  import {t} from '#lib/words.ts';
  import Calculator from '../Calculator.svelte';
  import {most, mulliganRules, mulligans} from '../calculators.ts';
  import Chances, {chanceText} from '../Chances.svelte';
  import Field from '../Field.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
</script>

<Calculator
  calculator={mulligans}
  served={data}
  title={t('tools.mulligans.title')}
  description={t('tools.mulligans.description')}
>
  {#snippet fields(form)}
    <Field name="deck" label={t('tools.deck')} bind:value={form.deck} />
    <Field name="hand" label={t('tools.hand')} bind:value={form.hand} />
    <Field
      name="wanted"
      label={t('tools.mulligans.wanted')}
      bind:value={form.wanted}
    />
    <Field
      name="least"
      label={t('tools.mulligans.least')}
      bind:value={form.least}
    />
    <Field
      name="most"
      label={t('tools.mulligans.most')}
      bind:value={form.most}
    />
    <Field
      name="looks"
      label={t('tools.mulligans.looks')}
      max={most.looks}
      bind:value={form.looks}
    />
    <Field
      name="rule"
      label={t('tools.mulligans.rule')}
      options={mulliganRules.map(rule => ({
        value: rule,
        label: t('tools.mulligans.rule.name', {rule}),
      }))}
      bind:value={form.rule}
    />
  {/snippet}

  {#snippet headline(answer)}
    {@const kept = answer.table.looks}
    <Stats
      stats={[
        {
          label: t('tools.mulligans.keptFirst'),
          value: chanceText(kept[0]?.kept),
        },
        {
          label: t('tools.mulligans.keptLast', {count: kept.length}),
          value: chanceText(kept.at(-1)?.kept_by_now),
        },
      ]}
    />
  {/snippet}

  {#snippet details(answer)}
    {@const kept = answer.table.looks}
    <Chances
      title={t('tools.mulligans.chart')}
      columns={[
        t('tools.mulligans.lookColumn'),
        t('tools.mulligans.cards'),
        t('tools.mulligans.reached'),
        t('tools.mulligans.kept'),
        t('tools.mulligans.keptByNow'),
      ]}
      rows={kept.map((each, at) => ({
        label: t('tools.mulligans.look', {number: at + 1}),
        values: [
          answer.looks[at].cards,
          each.reached,
          each.kept,
          each.kept_by_now,
        ],
      }))}
      charted={3}
    />
  {/snippet}

  {#snippet method(answer)}
    <p>
      {t('tools.mulligans.method', {
        least: answer.asked.least,
        most: answer.asked.most,
        wanted: answer.asked.wanted,
        deck: answer.asked.deck,
      })}
    </p>
  {/snippet}
</Calculator>
