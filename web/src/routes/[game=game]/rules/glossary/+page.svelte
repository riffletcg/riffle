<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import {anchor} from '../rules.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
  const letterId = (letter: string) => `letter-${letter.codePointAt(0)}`;
</script>

<Head
  title={t('layout.title', {page: t('rules.glossaryTitle', {game: name})})}
  description={t('rules.glossaryAbout')}
/>

<PageHeader
  eyebrow={t('rules.nav')}
  title={t('rules.glossaryTitle', {game: name})}
  subtitle={t('rules.glossaryAbout')}
>
  <p class="small">
    <a href={resolve('/[game=game]/rules', {game: params.game})}>
      {t('rules.all', {game: name})}
    </a>
  </p>
</PageHeader>

{#if data.letters.length}
  <nav aria-label={t('rules.letters')}>
    <ul class="letters">
      {#each data.letters as [letter] (letter)}
        <li><a href="#{letterId(letter)}">{letter}</a></li>
      {/each}
    </ul>
  </nav>
  {#each data.letters as [letter, terms] (letter)}
    <Panel title={letter} id={letterId(letter)}>
      <dl class="terms">
        {#each terms as term (`${term.document.id} ${term.term}`)}
          <div>
            <dt>
              {#if term.section}
                <a
                  href="{resolve('/[game=game]/rules/[document]', {
                    game: params.game,
                    document: term.document.id,
                  })}#{anchor(term.section)}"
                >
                  {term.term}
                </a>
                <span class="small">
                  {t('rules.inSection', {
                    section: term.section,
                    title: term.document.title,
                  })}
                </span>
              {:else}
                {term.term}
              {/if}
            </dt>
            {#if term.text}
              <dd>{term.text}</dd>
            {/if}
          </div>
        {/each}
      </dl>
    </Panel>
  {/each}
{:else}
  <EmptyState
    title={t('rules.glossaryNone', {game: name})}
    level={2}
    icon="info"
  >
    <p>{t('rules.noneText')}</p>
  </EmptyState>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .letters {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-block-end: var(--space-3);
    padding: 0;
    list-style: none;
  }

  .letters li + li {
    margin: 0;
  }

  .letters a {
    display: inline-grid;
    place-items: center;
    min-inline-size: var(--target);
    min-block-size: var(--target);
    font-weight: 600;
  }

  /* Each term and its meaning are grouped, so the list is not the kit's two-column grid. */
  .terms {
    display: block;
    margin: 0;
    overflow-wrap: anywhere;
  }

  .terms div + div {
    margin-block-start: var(--space-1-5);
  }

  .terms dd {
    margin: 0;
  }

  .terms .small {
    margin-inline-start: var(--space-1);
    color: var(--color-text-muted);
  }
</style>
