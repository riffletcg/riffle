<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const title = $derived(t('units.heading', {game: data.game}));
</script>

<Head
  title={t('layout.title', {page: title})}
  description={t('units.description', {game: data.game})}
/>

<PageHeader
  eyebrow={data.game}
  {title}
  subtitle={t('units.description', {game: data.game})}
/>

{#if data.units.length}
  <Panel title={t('units.count', {count: data.units.length})} id="units" flush>
    <Scrolling labelledby="units">
      <table>
        <thead>
          <tr>
            <th scope="col">{t('units.name')}</th>
            <th scope="col">{t('units.faction')}</th>
            <th scope="col">{t('units.rank')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.units as unit (unit.item)}
            <tr>
              <th scope="row">
                <a
                  href={resolve('/[game=units]/unit/[item]', {
                    game: params.game,
                    item: unit.item,
                  })}
                >
                  <bdi>{unit.name}</bdi>
                </a>
              </th>
              <td><bdi>{unit.faction}</bdi></td>
              <td><bdi>{unit.rank ?? t('value.none')}</bdi></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  </Panel>
{:else}
  <EmptyState title={t('units.none', {game: data.game})} />
{/if}

<GameNotice notices={data.notices} releases={[data.release]} />
