<script lang="ts">
  import {onMount} from 'svelte';
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import EventState from '#lib/components/play/EventState.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {eventKinds, type GroupEvent} from '#lib/events.ts';
  import {games as named, isGame} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Plan from './Plan.svelte';
  import type {PageProps} from './$types';
  import {when} from './when.ts';

  const {data, form}: PageProps = $props();

  // The reader's own time shows once scripts run, which the server cannot know.
  let scripted = $state(false);
  onMount(() => {
    scripted = true;
  });

  // Events still to come or being played, soonest first, and those finished, latest first.
  const coming = $derived(
    data.me ? data.events.filter(each => each.state !== 'done') : [],
  );
  const done = $derived(
    data.me ? data.events.filter(each => each.state === 'done').reverse() : [],
  );

  // The day of an event as a calendar leaf shows it, in the time zone the page gives times in.
  const leaf = (part: 'month' | 'day', at: string) =>
    new Intl.DateTimeFormat(page.data.messages.locale, {
      [part]: part === 'month' ? 'short' : 'numeric',
      timeZone: 'UTC',
    }).format(new Date(at));
</script>

<Head
  title={t('layout.title', {page: t('events.title')})}
  description={t('events.description')}
  indexed={false}
/>

{#snippet rows(events: GroupEvent[])}
  <ul class="events">
    {#each events as each (each.event_id)}
      <li>
        <span class="leaf" aria-hidden="true">
          <span class="month">{leaf('month', each.starts_at)}</span>
          <span class="day">{leaf('day', each.starts_at)}</span>
        </span>
        <span class="what">
          <a href={resolve('/events/[event]', {event: each.event_id})}>
            <bdi>{each.name}</bdi>
          </a>
          <span class="small">
            {t('events.about', {
              game: isGame(each.game_id)
                ? t(named[each.game_id].name)
                : each.game_id,
              format: each.format,
              kind: t(eventKinds[each.kind] ?? 'events.kind.other'),
              when: when(each.starts_at, scripted),
            })}
          </span>
        </span>
        <span class="where">
          <EventState state={each.state} />
          <span class="small">
            {t('events.registeredCount', {count: each.registered})}
          </span>
        </span>
      </li>
    {/each}
  </ul>
{/snippet}

<PageHeader title={t('events.title')} subtitle={t('events.description')}>
  {#snippet actions()}
    {#if data.me && data.groups.length}
      <a class="button jump" href="#hold">{t('events.hold')}</a>
    {/if}
  {/snippet}
</PageHeader>

{#if !data.me}
  <SignedOut
    icon="events"
    title={t('events.signedOut')}
    note={t('events.intro')}
  />
{:else}
  <div class="columns">
    <div>
      {#if data.events.length}
        {#if coming.length}
          <Panel title={t('events.coming')} flush>
            {@render rows(coming)}
          </Panel>
        {/if}
        {#if done.length}
          <Panel title={t('events.done')} flush>
            {@render rows(done)}
          </Panel>
        {/if}
      {:else}
        <EmptyState title={t('events.none')} icon="events">
          <p>{t('events.intro')}</p>
        </EmptyState>
      {/if}
    </div>

    <Panel title={t('events.hold')} id="hold">
      <p role="status" class="held">
        {#if form?.held}
          <Status tone="good">{t('events.heldIt')}</Status>
          <a href={resolve('/events/[event]', {event: form.held})}>
            {t('events.openIt')}
          </a>
        {/if}
      </p>
      {#if data.groups.length}
        {#if form?.problem}
          <Refusal problem={form.problem} />
        {/if}
        <form method="post" action="?/hold">
          <Fields>
            <div>
              <label for="group">{t('events.group')}</label>
              <select id="group" name="group" required>
                {#each data.groups as group (group.group_id)}
                  <option value={group.group_id}>{group.name}</option>
                {/each}
              </select>
            </div>
            <div>
              <label for="name">{t('events.name')}</label>
              <input id="name" name="name" maxlength="200" required />
            </div>
            <div>
              <label for="game">{t('events.game')}</label>
              <select id="game" name="game">
                {#each data.games as game (game)}
                  <option value={game}>{t(named[game].name)}</option>
                {/each}
              </select>
            </div>
            <div>
              <label for="format">{t('events.format')}</label>
              <input id="format" name="format" required />
            </div>
            <div>
              <label for="kind">{t('events.kind')}</label>
              <select id="kind" name="kind">
                {#each Object.entries(eventKinds) as [kind, words] (kind)}
                  <option value={kind}>{t(words)}</option>
                {/each}
              </select>
            </div>
            <div>
              <label for="starts">{t('events.startsUtc')}</label>
              <input id="starts" name="starts" type="datetime-local" required />
            </div>
            <Plan />
          </Fields>
          <button>{t('events.holdIt')}</button>
        </form>
      {:else}
        <p>{t('events.noGroups')}</p>
      {/if}
    </Panel>
  </div>
{/if}

<style>
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 24rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  /* The form sits beside the events on a wide screen, so the link to it is needed only on a narrow one. */
  @media (width >= 64rem) {
    .jump {
      display: none;
    }
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }
  }

  .events {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .events > li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding: var(--space-1-5) var(--space-2);
  }

  .events > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .leaf {
    display: grid;
    justify-items: center;
    inline-size: 3.25rem;
    padding-block: var(--space-0-5);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-small);
    background: var(--color-shade);
    line-height: var(--leading-tight);
  }

  .month {
    color: var(--color-link);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  .day {
    font-size: var(--size-heading);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .what,
  .where {
    display: grid;
    gap: var(--space-0-5);
    min-inline-size: 0;
  }

  .what a {
    font-weight: 650;
  }

  .where {
    justify-items: end;
    text-align: end;
  }

  /* On a narrow screen the state goes under the name, beside the leaf. */
  @media (width < 40rem) {
    .events > li {
      grid-template-columns: auto minmax(0, 1fr);
    }

    .where {
      grid-column: 2;
      justify-items: start;
      text-align: start;
    }
  }

  .held {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-2);
    padding: var(--space-1-5) var(--space-2);
    border-radius: var(--radius-small);
    background: var(--tone-good-bg);
  }

  /* The line that says an event was held stays out of the way until it does. */
  .held:not(:has(*)) {
    display: none;
  }
</style>
