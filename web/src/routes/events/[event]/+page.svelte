<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import EventState from '#lib/components/play/EventState.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import SignedOut from '#lib/components/SignedOut.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {eventKinds, type RoundTable} from '#lib/events.ts';
  import {games as named, isGame} from '#lib/games.ts';
  import {person, type Place} from '#lib/people.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  const latest = $derived(data.me ? (data.rounds.at(-1) ?? []) : []);
  const running = $derived(data.me && data.event.state === 'running');
  // The tables of the round being played whose result the reader may record:
  // their own, or every one for the organiser.
  const reportable = $derived(
    running
      ? latest.filter(
          table =>
            table.second_id &&
            (data.organiser ||
              [table.first_id, table.second_id].includes(data.me)),
        )
      : [],
  );
  const mine = $derived(
    latest.find(table =>
      [table.first_id, table.second_id].includes(data.me ?? ''),
    ),
  );

  const who = (id: string | null | undefined, place?: Place) =>
    person(id, data.me ?? '', data.me ? data.names : {}, place);
  const own = $derived(data.me ? data.event.registration : undefined);
  // The rounds, the one being played first.
  const newestFirst = $derived(
    data.me
      ? data.rounds.map((round, at) => ({round, number: at + 1})).reverse()
      : [],
  );
  // What the reader can do sits beside what the event has to show.
  const steps = $derived(
    data.me &&
      (data.event.state === 'open' ||
        Boolean(own) ||
        (data.organiser && data.event.state !== 'done') ||
        (running && mine)),
  );
  const shows = $derived(
    data.me &&
      (Boolean(data.registrations) ||
        data.rounds.length > 0 ||
        data.standings.length > 0 ||
        (data.organiser && data.event.state !== 'open')),
  );
  const tableWords = (table: RoundTable) =>
    t('events.table', {
      table: table.table_no,
      first: who(table.first_id, 'inside'),
      second: who(table.second_id, 'inside'),
    });
  const recorded = (table: RoundTable) =>
    table.first_wins !== null && table.first_wins !== undefined;
  const result = (table: RoundTable) =>
    !table.second_id
      ? t('events.bye')
      : !recorded(table)
        ? t('events.noResult')
        : t('events.result', {
            first: table.first_wins ?? 0,
            second: table.second_wins ?? 0,
            draws: table.draws ?? 0,
          });
</script>

<Head
  title={t('layout.title', {
    page: data.me ? data.event.name : t('events.title'),
  })}
  description={t('events.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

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
      at: new Date(data.event.starts_at),
    })}
  >
    <p class="standing">
      <EventState state={data.event.state} />
      <span>{t('events.registeredCount', {count: data.event.registered})}</span>
      {#if data.event.moderation === 'held'}
        <Status tone="warning">{t('events.held')}</Status>
      {/if}
    </p>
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
        {#if data.organiser && data.event.state !== 'done'}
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
          </Panel>
        {/if}

        {#if data.event.state === 'open' || own}
          <Panel title={t('events.registration')}>
            {#if own}
              <p>
                <Status tone="good">
                  {t('events.youRegistered', {at: new Date(own.registered_at)})}
                </Status>
              </p>
              <p class="small">
                {own.submitted_at
                  ? t('events.submittedAt', {
                      at: new Date(own.submitted_at),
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
        {#if reportable.length}
          <Panel title={t('events.report')}>
            {#each reportable as table (table.table_no)}
              <form method="post" action="?/report" class="result">
                <fieldset>
                  <legend>{tableWords(table)}</legend>
                  <input type="hidden" name="round" value={table.round} />
                  <input type="hidden" name="table" value={table.table_no} />
                  <Fields>
                    <div>
                      <label for="first-{table.table_no}">
                        {t('events.wonBy', {
                          who: who(table.first_id, 'inside'),
                        })}
                      </label>
                      <input
                        id="first-{table.table_no}"
                        name="first"
                        type="number"
                        min="0"
                        required
                        value={table.first_wins ?? 0}
                      />
                    </div>
                    <div>
                      <label for="second-{table.table_no}">
                        {t('events.wonBy', {
                          who: who(table.second_id, 'inside'),
                        })}
                      </label>
                      <input
                        id="second-{table.table_no}"
                        name="second"
                        type="number"
                        min="0"
                        required
                        value={table.second_wins ?? 0}
                      />
                    </div>
                    <div>
                      <label for="draws-{table.table_no}">
                        {t('events.draws')}
                      </label>
                      <input
                        id="draws-{table.table_no}"
                        name="draws"
                        type="number"
                        min="0"
                        required
                        value={table.draws ?? 0}
                      />
                    </div>
                  </Fields>
                  <button>{t('events.record')}</button>
                </fieldset>
              </form>
            {/each}
          </Panel>
        {/if}

        {#if data.standings.length}
          <Panel title={t('events.standings')} id="standings" flush>
            <Scrolling labelledby="standings">
              <table aria-labelledby="standings">
                <thead>
                  <tr>
                    <th scope="col" class="number">{t('events.place')}</th>
                    <th scope="col">{t('events.player')}</th>
                    <th scope="col" class="number">{t('events.points')}</th>
                    <th scope="col" class="number">{t('events.wins')}</th>
                    <th scope="col" class="number">{t('events.losses')}</th>
                    <th scope="col" class="number">{t('events.draws')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each data.standings as standing, place (standing.user_id)}
                    <tr class:you={standing.user_id === data.me}>
                      <td class="number place">{place + 1}</td>
                      <th scope="row">{who(standing.user_id)}</th>
                      <td class="number points">{standing.points}</td>
                      <td class="number">{standing.wins}</td>
                      <td class="number">{standing.losses}</td>
                      <td class="number">{standing.draws}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </Scrolling>
          </Panel>
        {/if}

        {#each newestFirst as { round, number } (number)}
          <Panel
            title={t('events.round', {round: number})}
            id="round-{number}"
            flush
          >
            <Scrolling labelledby="round-{number}">
              <table aria-labelledby="round-{number}">
                <thead>
                  <tr>
                    <th scope="col" class="number">{t('events.tableNo')}</th>
                    <th scope="col">{t('events.first')}</th>
                    <th scope="col">{t('events.second')}</th>
                    <th scope="col">{t('events.resultHeading')}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each round as table (table.table_no)}
                    <tr>
                      <th scope="row" class="number">{table.table_no}</th>
                      <td>{who(table.first_id)}</td>
                      <td class:bye={!table.second_id}>
                        {table.second_id
                          ? who(table.second_id)
                          : t('events.bye')}
                      </td>
                      <td class:pending={table.second_id && !recorded(table)}>
                        {result(table)}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </Scrolling>
          </Panel>
        {/each}

        {#if data.organiser && data.event.state !== 'open'}
          <Panel title={t('events.calls')} id="calls">
            {#if data.calls.length}
              <ul aria-labelledby="calls" class="entries">
                {#each data.calls as call (call.call_id)}
                  <li>
                    <p>
                      {t('events.calledAt', {
                        who: who(call.caller_id),
                        table: call.table_no,
                        round: call.round,
                        at: new Date(call.called_at),
                      })}
                      <strong class:open={!call.resolved_at}>
                        {call.resolved_at
                          ? t('events.resolvedAs', {
                              resolution: call.resolution ?? '',
                            })
                          : t('events.unresolved')}
                      </strong>
                    </p>
                    {#if !call.resolved_at}
                      <form method="post" action="?/resolve" class="resolve">
                        <input type="hidden" name="call" value={call.call_id} />
                        <div class="grow">
                          <label for="resolution-{call.call_id}">
                            {t('events.resolution', {table: call.table_no})}
                          </label>
                          <input
                            id="resolution-{call.call_id}"
                            name="resolution"
                            required
                          />
                        </div>
                        <button>{t('events.resolve')}</button>
                      </form>
                    {/if}
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="small">{t('events.noCalls')}</p>
            {/if}
          </Panel>
        {/if}

        {#if data.registrations}
          <Panel title={t('events.registrations')} id="registrations">
            {#if data.registrations.length}
              <ul aria-labelledby="registrations" class="entries">
                {#each data.registrations as entry (entry.user_id)}
                  <li>
                    <p>
                      <strong>{who(entry.user_id)}</strong>
                      <span class="small">
                        {t('events.registeredAt', {
                          at: new Date(entry.registered_at),
                        })}
                      </span>
                    </p>
                    <p>
                      <Status tone={entry.submitted_at ? 'good' : 'neutral'}>
                        {entry.submitted_at
                          ? t('events.submittedAt', {
                              at: new Date(entry.submitted_at),
                              locked: entry.locked_at ? 'yes' : 'no',
                            })
                          : t('events.noList')}
                      </Status>
                    </p>
                    {#if entry.list_text}
                      <details open>
                        <summary>
                          {t('events.listOf', {
                            who: who(entry.user_id, 'inside'),
                          })}
                        </summary>
                        <pre><bdi>{entry.list_text}</bdi></pre>
                      </details>
                    {/if}
                  </li>
                {/each}
              </ul>
            {:else}
              <EmptyState title={t('events.noneRegistered')} icon="events" />
            {/if}
          </Panel>
        {/if}
      </div>
    {/if}
  </div>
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

  .result + .result {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .result fieldset {
    margin: 0;
  }

  .result legend {
    font-size: var(--size-text);
    font-weight: 650;
  }

  /* A name stays on one line, and a narrow screen scrolls the table instead. */
  table :is(th, td) {
    white-space: nowrap;
  }

  .place,
  .points {
    font-weight: 650;
  }

  .you > * {
    background: var(--color-tint);
  }

  .bye,
  .pending {
    color: var(--color-text-muted);
  }

  .entries {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .entries > li {
    margin: 0;
    padding-block: var(--space-1-5);
  }

  .entries > li:first-child {
    padding-block-start: 0;
  }

  .entries > li:last-child {
    padding-block-end: 0;
  }

  .entries > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .entries p {
    margin-block-end: var(--space-1);
  }

  .open {
    color: var(--tone-warning);
  }

  .resolve {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-1) var(--space-2);
  }

  .resolve input {
    margin: 0;
  }

  .grow {
    flex: 1 1 16rem;
  }

  summary {
    min-block-size: 1.5rem;
    color: var(--color-text-muted);
    font-size: var(--size-small);
    cursor: pointer;
  }

  pre {
    margin-block-start: var(--space-1);
    padding: var(--space-1-5) var(--space-2);
    border: 0.0625rem solid var(--color-line);
    border-radius: var(--radius-small);
    background: var(--color-shade);
    white-space: pre-wrap;
  }
</style>
