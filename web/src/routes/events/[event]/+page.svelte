<script lang="ts">
  import {onMount} from 'svelte';
  import {invalidateAll} from '$app/navigation';
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import EventState from '#lib/components/play/EventState.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import Comments from '#lib/components/social/Comments.svelte';
  import Liking from '#lib/components/social/Liking.svelte';
  import {
    cutQuestion,
    eventKinds,
    refreshSeconds,
    reportable,
    seatOf,
  } from '#lib/events.ts';
  import {games as named, isGame} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../report/moderated.ts';
  import Plan from '../Plan.svelte';
  import {when} from '../when.ts';
  import {eventPeople} from '../who.ts';
  import Calls from './Calls.svelte';
  import CutOdds from './CutOdds.svelte';
  import Judges from './Judges.svelte';
  import Registrations from './Registrations.svelte';
  import Results from './Results.svelte';
  import Round from './Round.svelte';
  import Standings from './Standings.svelte';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // What the event's stream names each change, and `ready` once it opens.
  const changes = [
    'ready',
    'event',
    'registration',
    'pairing',
    'result',
    'judge_call',
  ];

  // The reader's own time, and the choice to keep the page up to date, show
  // once scripts run, which the server cannot know.
  let scripted = $state(false);
  onMount(() => {
    scripted = true;
  });
  const said = (at: string) => when(at, scripted);

  const me = $derived(data.me ?? '');
  const latest = $derived(data.me ? (data.rounds.at(-1) ?? []) : []);
  const running = $derived(data.me && data.event.state === 'running');
  const ongoing = $derived(data.me && data.event.state !== 'done');
  const results = $derived(
    running && data.me ? reportable(latest, me, data.organiser) : [],
  );
  const mine = $derived(seatOf(latest, me));
  const reported = $derived(
    data.me
      ? reportHref(
          {kind: 'events.event', id: data.event.event_id},
          data.event.organiser_id,
        )
      : undefined,
  );

  const who = $derived(
    data.me
      ? eventPeople(
          [...(data.registrations ?? []), ...data.standings],
          me,
          data.names,
        )
      : eventPeople([], me, {}),
  );
  const own = $derived(data.me ? data.event.registration : undefined);
  // The rounds, the one being played first.
  const newestFirst = $derived(
    data.me
      ? data.rounds.map((tables, at) => ({tables, number: at + 1})).reverse()
      : [],
  );
  // What the reader can do sits beside what the event has to show.
  const steps = $derived(
    data.me &&
      (data.event.state === 'open' ||
        Boolean(own) ||
        (data.organiser && ongoing) ||
        (data.judging && ongoing) ||
        (running && mine)),
  );
  const shows = $derived(
    data.me &&
      (Boolean(data.registrations) ||
        data.rounds.length > 0 ||
        data.standings.length > 0 ||
        data.standingsProblems.length > 0 ||
        (data.judging && data.event.state !== 'open')),
  );

  const question = $derived(
    data.me && running
      ? cutQuestion(
          data.event,
          data.scoring,
          data.rounds,
          data.standings,
          me,
          data.drawn,
        )
      : undefined,
  );

  // While the event is open or running, the page follows its stream and reads
  // the event again each time it changes, and once when the stream opens, for
  // what changed before. Where the service cannot stream, the page reads the
  // event again every so often instead, while it is shown. Either waits while
  // the reader types in one of the page's fields, and the reader may pause it.
  let following = $state(true);
  let streamed = $state(true);
  let waiting = false;

  /** Reads the event again, or once the reader stops typing. */
  function reread() {
    waiting = Boolean(
      document.querySelector(
        ':is(input:not([type="checkbox"]), select, textarea):focus',
      ),
    );
    if (!waiting) {
      void invalidateAll();
    }
  }

  $effect(() => {
    if (!following || !ongoing || !data.me) {
      return;
    }
    const caughtUp = () => {
      if (waiting) {
        reread();
      }
    };
    addEventListener('focusout', caughtUp);
    if (!streamed) {
      const timer = setInterval(() => {
        if (document.visibilityState === 'visible') {
          reread();
        }
      }, refreshSeconds * 1000);
      return () => {
        clearInterval(timer);
        removeEventListener('focusout', caughtUp);
      };
    }
    const stream = new EventSource(
      resolve('/events/[event]/stream', {event: data.event.event_id}),
    );
    for (const change of changes) {
      stream.addEventListener(change, reread);
    }
    // A stream the service refused is closed for good; one that dropped is opened again by the browser.
    stream.onerror = () => {
      if (stream.readyState === EventSource.CLOSED) {
        streamed = false;
      }
    };
    return () => {
      stream.close();
      removeEventListener('focusout', caughtUp);
    };
  });
</script>

<Head
  title={t('layout.title', {
    page: data.me ? data.event.name : t('events.title'),
  })}
  description={t('events.description')}
  indexed={false}
/>

{#if !data.me}
  <PageHeader title={t('events.title')} subtitle={t('events.description')} />
  <SignedOut
    icon="events"
    title={t('events.signedOut')}
    note={t('events.intro')}
  />
{:else}
  <PageHeader
    eyebrow={t('events.title')}
    title={data.event.name}
    subtitle={t('events.about', {
      game: isGame(data.event.game_id)
        ? t(named[data.event.game_id].name)
        : data.event.game_id,
      format: data.event.format,
      kind: t(eventKinds[data.event.kind] ?? 'events.kind.other'),
      when: said(data.event.starts_at),
    })}
  >
    <p class="standing">
      <EventState state={data.event.state} />
      <span>{t('events.registeredCount', {count: data.event.registered})}</span>
      {#if data.event.moderation === 'held'}
        <Status tone="warning">{t('events.held')}</Status>
      {/if}
      {#if !data.organiser}
        <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
        <a href={reported}>{t('events.reportEvent')}</a>
      {/if}
    </p>
    {#if data.event.swiss_rounds || data.event.top_cut}
      <p class="small plan">
        {t('events.planned', {
          shown: data.event.swiss_rounds
            ? data.event.top_cut
              ? 'both'
              : 'rounds'
            : 'cut',
          rounds: data.event.swiss_rounds ?? 0,
          cut: data.event.top_cut ?? 0,
        })}
      </p>
    {/if}
    {#if scripted && ongoing}
      <p class="following small">
        <label>
          <input type="checkbox" bind:checked={following} />
          {t('events.live')}
        </label>
        <span>
          {streamed
            ? t('events.liveExplain')
            : t('events.polled', {seconds: refreshSeconds})}
        </span>
      </p>
    {/if}
    {#snippet actions()}
      <a class="button quiet" href={resolve('/events')}>{t('events.back')}</a>
    {/snippet}
  </PageHeader>

  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.called}
      <Status tone="good">
        {t('events.judgeCalled', {table: form.called})}
      </Status>
    {/if}
  </p>

  <div class="columns" class:single={!steps || !shows}>
    {#if steps}
      <div class="steps">
        {#if data.organiser && ongoing}
          <Panel title={t('events.organise')}>
            <div class="buttons">
              {#if data.event.state === 'open'}
                <form method="post" action="?/start">
                  <button>{t('events.start')}</button>
                </form>
              {:else}
                <form method="post" action="?/pair">
                  <button>{t('events.pair')}</button>
                </form>
                <form method="post" action="?/finish">
                  <button class="quiet">{t('events.finish')}</button>
                </form>
              {/if}
            </div>
            <form method="post" action="?/plan" class="plan-form">
              <Fields>
                <Plan
                  rounds={data.event.swiss_rounds}
                  cut={data.event.top_cut}
                  recommended={data.recommended}
                />
              </Fields>
              <button class="quiet">{t('events.savePlan')}</button>
            </form>
          </Panel>
        {/if}

        {#if data.judging && ongoing}
          <Judges
            judges={data.judges}
            appointable={data.appointable}
            organiser={data.organiser}
            {who}
          />
        {/if}

        {#if data.event.state === 'open' || own}
          <Panel title={t('events.registration')}>
            {#if own}
              <p>
                <Status tone="good">
                  {t('events.youRegistered', {when: said(own.registered_at)})}
                </Status>
              </p>
              <p class="small">
                {own.submitted_at
                  ? t('events.submittedAt', {
                      when: said(own.submitted_at),
                      locked:
                        data.event.state !== 'open' && own.locked_at
                          ? 'yes'
                          : 'no',
                    })
                  : t('events.noList')}
              </p>
              {#if data.event.state === 'open'}
                <form method="post" action="?/withdraw">
                  <button class="quiet">{t('events.withdraw')}</button>
                </form>
              {/if}
            {:else}
              <p>{t('events.registrationExplain')}</p>
              <form method="post" action="?/register">
                <button>{t('events.register')}</button>
              </form>
            {/if}
            {#if data.event.state === 'open'}
              <p class="small explain">
                <Message id="events.submitExplain" />
              </p>
            {/if}
          </Panel>
        {/if}

        {#if running && mine}
          <Panel title={t('events.judge')}>
            <p class="small">{t('events.judgeExplain')}</p>
            <form method="post" action="?/callJudge">
              <input type="hidden" name="round" value={mine.round} />
              <input type="hidden" name="table" value={mine.table_no} />
              <button class="quiet">
                {t('events.callJudge', {table: mine.table_no})}
              </button>
            </form>
          </Panel>
        {/if}
      </div>
    {/if}

    {#if shows}
      <div class="shows">
        {#if results.length}
          <Results tables={results} {who} />
        {/if}
        {#if data.standings.length || data.standingsProblems.length}
          <Standings
            standings={data.standings}
            problems={data.standingsProblems}
            {me}
            {who}
          />
        {/if}
        {#if question}
          <CutOdds {question} {me} {who} />
        {/if}
        {#each newestFirst as { tables, number } (number)}
          <Round {tables} {number} {who} />
        {/each}
        {#if data.judging && data.event.state !== 'open'}
          <Calls calls={data.calls} {me} {who} {said} />
        {/if}
        {#if data.registrations}
          <Registrations
            registrations={data.registrations}
            {me}
            organiserId={data.event.organiser_id}
            organiser={data.organiser}
            open={data.event.state === 'open'}
            {who}
            {said}
          />
        {/if}
      </div>
    {/if}
  </div>

  {#if data.likes}
    <Liking
      kind="events.event"
      id={data.event.event_id}
      likes={data.likes}
      signedIn
      what={data.event.name}
    />
  {/if}
  <Comments
    kind="events.event"
    id={data.event.event_id}
    comments={data.comments}
    {me}
    names={data.names}
    refused={data.commentsRefused}
    more={data.moreComments
      ? `?${new URLSearchParams({comments: data.moreComments})}`
      : undefined}
  />
{/if}

<style>
  .standing {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-0-5) var(--space-2);
    margin-block-end: 0;
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .following {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-0-5) var(--space-2);
    margin-block: var(--space-1) 0;
  }

  .following label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-0-5);
    color: var(--color-text);
    font-weight: 600;
  }

  .following input {
    margin: 0;
  }

  .plan {
    margin-block: var(--space-1) 0;
  }

  .plan-form {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-1-5);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .told:not(:has(*)) {
    display: none;
  }

  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 22rem);
    align-items: start;
    gap: 0 var(--space-3);
  }

  .steps {
    grid-column: 2;
    grid-row: 1;
  }

  .single {
    grid-template-columns: minmax(0, 1fr);
  }

  .single .steps {
    grid-column: auto;
    grid-row: auto;
    max-inline-size: var(--measure);
  }

  @media (width < 64rem) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
    }

    .steps {
      grid-column: auto;
      grid-row: auto;
    }
  }

  .explain {
    margin-block: var(--space-2) 0;
    padding-block-start: var(--space-1-5);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  /* A name stays on one line, and a narrow screen scrolls the table instead. */
  .shows :global(table :is(th, td)) {
    white-space: nowrap;
  }
</style>
