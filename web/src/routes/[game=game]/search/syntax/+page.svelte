<script lang="ts">
  import {resolve} from '$app/paths';
  import Columns from '#lib/components/cards/Columns.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {Field} from '../fields.ts';
  import {rules, tips, type Rule} from '../tips.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
  const order: Rule[] = [
    'and',
    'or',
    'group',
    'not',
    'quoted',
    'word',
    'exact',
  ];

  /** The values a field's own kind names: an order's spellings, colours' letters and names, or a flag's word. */
  function values(field: Field): string[] {
    if (['colors', 'ordered', 'flag'].includes(field.kind)) {
      return (field.values ?? []).map(each =>
        Array.isArray(each) ? each.join(' ') : each,
      );
    }
    return field.currency ? [field.currency] : [];
  }
</script>

<Head
  title={t('layout.title', {page: t('search.syntax.title', {game: name})})}
  description={t('search.syntax.description', {game: name})}
/>

<PageHeader
  eyebrow={name}
  title={t('search.syntax.title', {game: name})}
  subtitle={t('search.syntax.intro')}
/>

<Columns>
  <Panel title={t('search.syntax.rules')} flush>
    <dl class="rules">
      {#each order as rule (rule)}
        <dt>
          <a
            href={resolve(
              `/[game=game]/search?${new URLSearchParams({q: rules[params.game][rule]})}`,
              {game: params.game},
            )}
          >
            <code>{rules[params.game][rule]}</code>
          </a>
        </dt>
        <dd>{t('search.syntax.rule', {rule})}</dd>
      {/each}
    </dl>
  </Panel>

  <Panel title={t('search.syntax.fields')} id="fields" flush>
    <p class="about">
      {t('search.syntax.fieldsIntro', {example: tips[params.game][0].q})}
    </p>
    <Scrolling labelledby="fields">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('search.syntax.field')}</th>
            <th scope="col">{t('search.syntax.names')}</th>
            <th scope="col">{t('search.syntax.compares')}</th>
            <th scope="col">{t('search.syntax.values')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.fields as field (field.names[0])}
            <tr>
              <th scope="row">{t('search.field', {field: field.names[0]})}</th>
              <td class="codes">
                {#each field.names as each (each)}
                  <code>{each}</code>
                {/each}
              </td>
              <td>
                {t('search.kind', {
                  kind: field.kind,
                  within: String(field.within ?? false),
                })}
              </td>
              <td class="codes">
                {#each values(field) as each (each)}
                  <code>{each}</code>
                {/each}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>

  {#snippet side()}
    <p class="small">
      <a href={resolve('/[game=game]/search', {game: params.game})}>
        {t('search.title', {game: name})}
      </a>
    </p>
  {/snippet}
</Columns>

<style>
  .rules {
    display: grid;
    grid-template-columns: minmax(0, auto) minmax(0, 1fr);
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .rules dt,
  .rules dd {
    margin: 0;
  }

  .rules a {
    text-decoration: none;
  }

  .rules a:hover code {
    background: var(--color-tint);
  }

  .about {
    padding: var(--space-1-5) var(--space-2) 0;
  }

  .codes code {
    display: inline-block;
    margin-inline-end: var(--space-0-5);
    white-space: nowrap;
  }

  /* On a narrow screen each rule's example stands above its words. */
  @media (width < 36rem) {
    .rules {
      grid-template-columns: minmax(0, 1fr);
    }

    .rules dd {
      margin-block-end: var(--space-1);
    }
  }
</style>
