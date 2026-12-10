<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import GameNotice from '#lib/components/GameNotice.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Find from '../Find.svelte';
  import {day, questionParts} from '../rules.ts';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
  const name = $derived(t(games[params.game].name));
</script>

<Head
  title={t('layout.title', {page: t('rules.questionsTitle', {game: name})})}
  description={t('rules.questionsAbout')}
/>

<PageHeader
  eyebrow={t('rules.nav')}
  title={t('rules.questionsTitle', {game: name})}
  subtitle={t('rules.questionsAbout')}
>
  <p class="small">
    <a href={resolve('/[game=game]/rules', {game: params.game})}>
      {t('rules.all', {game: name})}
    </a>
  </p>
</PageHeader>

{#if data.questions.length}
  <Find
    served={data}
    entries={async () => data.questions}
    parts={questionParts}
    label={t('rules.questionsFind')}
    counted={count => t('rules.questionsFound', {count})}
  >
    {#snippet children(found)}
      <ol class="questions">
        {#each found?.entries ?? data.questions as question (question.id)}
          <li>
            <h2>{question.question}</h2>
            <p>{question.answer}</p>
            <p class="small">
              {t('rules.source', {
                kind: question.source,
                reference: question.reference,
              })}
              {question.to
                ? t('rules.heldUntil', {
                    from: day(question.from),
                    to: day(question.to),
                  })
                : t('rules.holdsFrom', {from: day(question.from)})}
            </p>
          </li>
        {/each}
      </ol>
    {/snippet}
  </Find>
{:else}
  <EmptyState
    title={t('rules.questionsNone', {game: name})}
    level={2}
    icon="info"
  >
    <p>{t('rules.noneText')}</p>
  </EmptyState>
{/if}

<GameNotice game={params.game} releases={[data.release]} />

<style>
  .questions {
    margin-block: var(--space-3);
    padding: 0;
    list-style: none;
  }

  .questions li {
    margin-block-end: var(--space-3);
  }

  h2 {
    margin-block-end: var(--space-0-5);
    font-size: var(--size-text);
  }

  p {
    margin-block: 0 var(--space-0-5);
  }

  .small {
    color: var(--color-text-muted);
  }
</style>
