<script lang="ts">
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import Stats from '#lib/components/Stats.svelte';
  import {number, shown, t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  // A yes or no is said in words; any other fact is shown as the data gives it.
  const written = (value: unknown) =>
    typeof value === 'boolean'
      ? t('unit.flag', {value: String(value)})
      : shown(value);

  const stats = $derived([
    {
      label: t('unit.points'),
      value: data.now ? data.now.amount : t('value.unknown'),
    },
    {label: t('units.rank'), value: data.rank ?? t('value.none')},
    {
      label: t('unit.models'),
      value: data.now ? data.now.models : t('value.unknown'),
    },
  ]);
</script>

<Head
  title={t('layout.title', {page: data.name})}
  description={t('unit.description', {name: data.name, game: data.game})}
/>

<PageHeader eyebrow={data.game} title={data.name} subtitle={data.faction} />

<Stats {stats} />

<Panel title={t('unit.facts')} id="facts">
  <dl>
    <dt>{t('units.faction')}</dt>
    <dd><bdi>{data.faction}</bdi></dd>
    <dt>{t('unit.keywords')}</dt>
    <dd><bdi>{shown(data.keywords)}</bdi></dd>
    {#each data.columns as column (column.label)}
      <dt>{t(column.label)}</dt>
      <dd>{written(column.value)}</dd>
    {/each}
  </dl>
</Panel>

<Panel title={t('unit.pointsTitle')} id="points" flush>
  {#if data.points.length}
    <Scrolling labelledby="points">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('unit.edition')}</th>
            <th scope="col" class="number">{t('unit.from')}</th>
            <th scope="col" class="number">{t('unit.models')}</th>
            <th scope="col" class="number">{t('unit.points')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.points as each (`${each.edition}/${each.models}`)}
            <tr>
              <th scope="row"><bdi>{each.edition}</bdi></th>
              <td class="number">
                {each.from
                  ? t('unit.day', {day: new Date(each.from)})
                  : t('value.unknown')}
              </td>
              <td class="number">{number(each.models)}</td>
              <td class="number">{number(each.amount)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p class="empty">{t('unit.noPoints')}</p>
  {/if}
</Panel>

<Panel title={t('unit.upgrades')} id="upgrades">
  {#if data.slots.length}
    <p class="small">
      {t('unit.upgradesIntro', {edition: data.edition ?? ''})}
    </p>
    {#each data.slots as slot, at (slot.group)}
      <h3 id="slot-{at}">
        {t('unit.slot', {group: slot.group, slots: slot.slots})}
      </h3>
      <ul aria-labelledby="slot-{at}">
        {#each slot.upgrades as upgrade (upgrade.item)}
          <li>
            <bdi>{upgrade.name}</bdi>
            {#if upgrade.points !== undefined}
              <span class="points">
                {t('unit.pointsNow', {points: upgrade.points})}
              </span>
            {/if}
          </li>
        {/each}
      </ul>
    {/each}
  {:else}
    <p>{t('unit.noUpgrades')}</p>
  {/if}
</Panel>

<GameNotice notices={data.notices} releases={[data.release]} />

<style>
  h3 {
    margin-block: var(--space-2) var(--space-1);
    font-size: var(--size-text);
  }

  .points {
    color: var(--color-text-muted);
  }

  .empty {
    padding: var(--space-2) var(--space-3);
  }
</style>
