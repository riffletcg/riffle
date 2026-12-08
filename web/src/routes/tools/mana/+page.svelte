<script lang="ts">
  import Stats from '#lib/components/Stats.svelte';
  import {t} from '#lib/words.ts';
  import Calculator from '../Calculator.svelte';
  import {mana, most} from '../calculators.ts';
  import Chances, {chanceText} from '../Chances.svelte';
  import Field from '../Field.svelte';
  import {seenFields} from '../SeenFields.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
  const rows = Array.from({length: most.sources}, (_v, at) => at + 1);
</script>

<Calculator
  calculator={mana}
  served={data}
  title={t('tools.mana.title')}
  description={t('tools.mana.description')}
>
  {#snippet fields(form)}
    {@render seenFields(form)}
    <Field
      name="cost"
      label={t('tools.mana.cost')}
      note={t('tools.mana.costNote')}
      text
      bind:value={form.cost}
    />
    <p class="wide small">{t('tools.mana.sourcesNote')}</p>
    {#each rows as row (row)}
      <fieldset class="wide">
        <legend>{t('tools.mana.source', {number: row})}</legend>
        <div class="row">
          <Field
            name="makes{row}"
            label={t('tools.mana.makes')}
            text
            bind:value={form[`makes${row}`]}
          />
          <Field
            name="count{row}"
            label={t('tools.mana.count')}
            bind:value={form[`count${row}`]}
          />
        </div>
      </fieldset>
    {/each}
  {/snippet}

  {#snippet headline({at})}
    {#if at}
      <Stats
        stats={[
          {
            label: t('tools.seen'),
            value: at.seen,
            note: t('tools.seenNote', {turn: at.turn}),
          },
          {
            label: t('tools.mana.castable'),
            value: chanceText(at.chance.castable),
          },
          {
            label: t('tools.mana.enough'),
            value: chanceText(at.chance.enough_sources),
          },
          {
            label: t('tools.mana.givenEnough'),
            value: chanceText(at.chance.given_enough),
          },
        ]}
      />
    {/if}
  {/snippet}

  {#snippet details({turns})}
    {#if turns}
      <Chances
        title={t('tools.mana.chart')}
        columns={[
          t('tools.turnColumn'),
          t('tools.seen'),
          t('tools.mana.castable'),
          t('tools.mana.enough'),
          t('tools.mana.givenEnough'),
        ]}
        rows={turns.map(each => ({
          label: t('tools.turnName', {turn: each.turn}),
          values: [
            each.seen,
            each.chance.castable,
            each.chance.enough_sources,
            each.chance.given_enough,
          ],
        }))}
        charted={1}
      />
    {/if}
  {/snippet}

  {#snippet method()}
    <p>{t('tools.mana.method')}</p>
    <p>{t('tools.mana.methodHybrid')}</p>
    <p>{t('tools.mana.methodGiven')}</p>
    <p>{t('tools.seenMethod')}</p>
  {/snippet}
</Calculator>

<style>
  .row {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 0 var(--space-2);
  }
</style>
