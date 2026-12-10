<script lang="ts">
  import {resolve} from '$app/paths';
  import Columns from '#lib/components/cards/Columns.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Find from './Find.svelte';
  import {anchor, day, listedAtMost, sectionParts, type Hit} from './rules.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));

  /** Downloads the newest sections of the game's documents, for a search on this device. */
  async function sections() {
    const response = await fetch(
      resolve('/[game=game]/rules/sections.json', {game: params.game}),
    );
    if (!response.ok) {
      throw new Error(`The sections answered ${response.status}.`);
    }
    const listed: {sections: Hit[]} = await response.json();
    return listed.sections;
  }
</script>

<Head
  title={t('layout.title', {page: t('rules.title', {game: name})})}
  description={t('rules.description')}
/>

<PageHeader
  eyebrow={name}
  title={t('rules.title', {game: name})}
  subtitle={t('rules.description')}
>
  <p class="small">{t('rules.intro')}</p>
</PageHeader>

{#if data.documents.length}
  <Columns>
    <Find
      served={data}
      entries={sections}
      parts={sectionParts}
      limit={listedAtMost}
      label={t('rules.search')}
      counted={(count, listed) =>
        t('rules.found', {count, listed: listed < count ? listed : 'all'})}
    >
      {#snippet children(found)}
        {#if found?.entries.length}
          <ol class="hits">
            {#each found.entries as hit (`${hit.document} ${hit.section}`)}
              <li>
                <a
                  href="{resolve('/[game=game]/rules/[document]', {
                    game: params.game,
                    document: hit.document,
                  })}#{anchor(hit.section)}"
                >
                  <span class="number">{hit.section}</span>
                  {hit.heading}
                </a>
                <span class="small">{hit.title}</span>
                {#if hit.text}
                  <p>{hit.text}</p>
                {/if}
              </li>
            {/each}
          </ol>
        {/if}
      {/snippet}
    </Find>

    <Panel title={t('rules.documents')} id="documents" flush>
      <Scrolling labelledby="documents">
        <table>
          <thead>
            <tr>
              <th scope="col">{t('rules.document')}</th>
              <th scope="col">{t('rules.kindColumn')}</th>
              <th scope="col">{t('rules.version')}</th>
              <th scope="col">{t('rules.published')}</th>
              <th scope="col">{t('rules.effective')}</th>
              <th scope="col">{t('rules.textColumn')}</th>
              <th scope="col">{t('rules.earlier')}</th>
            </tr>
          </thead>
          <tbody>
            {#each data.documents as { current, earlier } (current.id)}
              <tr>
                <th scope="row">
                  <a
                    href={resolve('/[game=game]/rules/[document]', {
                      game: params.game,
                      document: current.id,
                    })}
                  >
                    {current.title}
                  </a>
                </th>
                <td>{t('rules.kind', {kind: current.kind})}</td>
                <td>{current.version}</td>
                <td>{t('rules.date', {date: day(current.published)})}</td>
                <td>
                  {current.effective
                    ? t('rules.date', {date: day(current.effective)})
                    : t('value.unknown')}
                </td>
                <td>{t('rules.text', {released: String(current.released)})}</td>
                <td>
                  {#each earlier as version, at (version.id)}
                    {#if at},{/if}
                    <a
                      href={resolve('/[game=game]/rules/[document]', {
                        game: params.game,
                        document: version.id,
                      })}
                    >
                      {version.version}
                    </a>
                  {:else}
                    {t('value.none')}
                  {/each}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </Scrolling>
    </Panel>

    {#if data.editions.length}
      <Panel title={t('rules.editions')} id="editions" flush>
        <Scrolling labelledby="editions">
          <table>
            <thead>
              <tr>
                <th scope="col">{t('rules.edition')}</th>
                <th scope="col">{t('rules.kindColumn')}</th>
                <th scope="col">{t('rules.from')}</th>
                <th scope="col">{t('rules.to')}</th>
              </tr>
            </thead>
            <tbody>
              {#each data.editions as edition (edition.id)}
                <tr>
                  <th scope="row">{edition.name}</th>
                  <td>{t('rules.editionKind', {kind: edition.kind})}</td>
                  <td>
                    {t('rules.editionFrom', {
                      date: day(edition.from),
                      basis: edition.basis,
                    })}
                  </td>
                  <td>
                    {edition.to
                      ? t('rules.date', {date: day(edition.to)})
                      : t('rules.inForce')}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </Scrolling>
      </Panel>
    {/if}

    {#snippet side()}
      <Panel title={t('rules.more')}>
        <ul class="more">
          <li>
            <a
              href={resolve('/[game=game]/rules/questions', {
                game: params.game,
              })}
            >
              {t('rules.questions')}
            </a>
            <span class="small">
              {t('rules.questionsCount', {count: data.questions})}
            </span>
          </li>
          <li>
            <a
              href={resolve('/[game=game]/rules/glossary', {game: params.game})}
            >
              {t('rules.glossary')}
            </a>
            <span class="small">{t('rules.glossaryAbout')}</span>
          </li>
        </ul>
      </Panel>
    {/snippet}
  </Columns>
{:else}
  <EmptyState title={t('rules.none', {game: name})} level={2} icon="info">
    <p>{t('rules.noneText')}</p>
  </EmptyState>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .hits {
    margin-block-end: var(--space-3);
    padding: 0;
    list-style: none;
  }

  .hits li {
    margin-block-end: var(--space-2);
  }

  .hits a {
    font-weight: 600;
  }

  .hits .small {
    display: block;
    color: var(--color-text-muted);
  }

  .hits p {
    margin-block: var(--space-0-5) 0;
  }

  .number {
    font-variant-numeric: tabular-nums;
  }

  .more {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .more .small {
    display: block;
    color: var(--color-text-muted);
  }
</style>
