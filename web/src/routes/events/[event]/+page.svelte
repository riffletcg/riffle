<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {eventKinds, eventStates, type RoundTable} from '#lib/events.ts';
  import {games as named, isGame} from '#lib/games.ts';
  import {person} from '#lib/people.ts';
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

  const who = (id: string | null | undefined) =>
    person(id, data.me ?? '', data.me ? data.names : {});
  const own = $derived(data.me ? data.event.registration : undefined);
  const tableWords = (table: RoundTable) =>
    t('events.table', {
      table: table.table_no,
      first: who(table.first_id),
      second: who(table.second_id),
    });
  const result = (table: RoundTable) =>
    !table.second_id
      ? t('events.bye')
      : table.first_wins === null || table.first_wins === undefined
        ? t('events.noResult')
        : t('events.result', {
            first: table.first_wins,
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
  <h1>{t('events.title')}</h1>
  <p><Message id="events.signedOut" /></p>
{:else}
  <h1><bdi>{data.event.name}</bdi></h1>
  <p>
    {t('events.about', {
      game: isGame(data.event.game_id)
        ? t(named[data.event.game_id].name)
        : data.event.game_id,
      format: data.event.format,
      kind: t(eventKinds[data.event.kind] ?? 'events.kind.other'),
      at: new Date(data.event.starts_at),
    })}
  </p>
  <p>
    {t(eventStates[data.event.state] ?? 'events.state.open')}
    {t('events.registeredCount', {count: data.event.registered})}
  </p>
  {#if data.event.moderation === 'held'}
    <p>{t('events.held')}</p>
  {/if}
  <p><a href={resolve('/events')}>{t('events.back')}</a></p>

  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status">
    {#if form?.called}
      {t('events.judgeCalled', {table: form.called})}
    {/if}
  </p>

  {#if data.event.state === 'open'}
    <h2>{t('events.registration')}</h2>
    {#if own}
      <p>
        {t('events.youRegistered', {at: new Date(own.registered_at)})}
        {own.submitted_at
          ? t('events.submittedAt', {
              at: new Date(own.submitted_at),
              locked: 'no',
            })
          : t('events.noList')}
      </p>
      <form method="post" action="?/withdraw">
        <button>{t('events.withdraw')}</button>
      </form>
    {:else}
      <p>{t('events.registrationExplain')}</p>
      <form method="post" action="?/register">
        <button>{t('events.register')}</button>
      </form>
    {/if}
    <p>
      <Message id="events.submitExplain" />
    </p>
  {:else if own}
    <h2>{t('events.registration')}</h2>
    <p>
      {t('events.youRegistered', {at: new Date(own.registered_at)})}
      {own.submitted_at
        ? t('events.submittedAt', {
            at: new Date(own.submitted_at),
            locked: own.locked_at ? 'yes' : 'no',
          })
        : t('events.noList')}
    </p>
  {/if}

  {#if data.organiser && data.event.state !== 'done'}
    <h2>{t('events.organise')}</h2>
    {#if data.event.state === 'open'}
      <form method="post" action="?/start">
        <button>{t('events.start')}</button>
      </form>
    {:else}
      <form method="post" action="?/pair" class="inline">
        <button>{t('events.pair')}</button>
      </form>
      <form method="post" action="?/finish" class="inline">
        <button>{t('events.finish')}</button>
      </form>
    {/if}
  {/if}

  {#if data.organiser && data.event.state !== 'open'}
    <h2 id="calls">{t('events.calls')}</h2>
    {#if data.calls.length}
      <ul aria-labelledby="calls" class="registrations">
        {#each data.calls as call (call.call_id)}
          <li>
            <p>
              {t('events.calledAt', {
                who: who(call.caller_id),
                table: call.table_no,
                round: call.round,
                at: new Date(call.called_at),
              })}
              {call.resolved_at
                ? t('events.resolvedAs', {resolution: call.resolution ?? ''})
                : t('events.unresolved')}
            </p>
            {#if !call.resolved_at}
              <form method="post" action="?/resolve">
                <input type="hidden" name="call" value={call.call_id} />
                <label for="resolution-{call.call_id}">
                  {t('events.resolution', {table: call.table_no})}
                </label>
                <input
                  id="resolution-{call.call_id}"
                  name="resolution"
                  required
                />
                <button>{t('events.resolve')}</button>
              </form>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p>{t('events.noCalls')}</p>
    {/if}
  {/if}

  {#if data.registrations}
    <h2 id="registrations">{t('events.registrations')}</h2>
    {#if data.registrations.length}
      <ul aria-labelledby="registrations" class="registrations">
        {#each data.registrations as entry (entry.user_id)}
          <li>
            <p>
              <strong>{who(entry.user_id)}</strong>
              {t('events.registeredAt', {at: new Date(entry.registered_at)})}
              {entry.submitted_at
                ? t('events.submittedAt', {
                    at: new Date(entry.submitted_at),
                    locked: entry.locked_at ? 'yes' : 'no',
                  })
                : t('events.noList')}
            </p>
            {#if entry.list_text}
              <p class="small">
                {t('events.listOf', {who: who(entry.user_id)})}
              </p>
              <pre><bdi>{entry.list_text}</bdi></pre>
            {/if}
          </li>
        {/each}
      </ul>
    {:else}
      <p>{t('events.noneRegistered')}</p>
    {/if}
  {/if}

  {#each data.rounds as round, at (at)}
    <h2 id="round-{at + 1}">{t('events.round', {round: at + 1})}</h2>
    <Scrolling labelledby="round-{at + 1}">
      <table aria-labelledby="round-{at + 1}">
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
              <td>
                {table.second_id ? who(table.second_id) : t('events.bye')}
              </td>
              <td>{result(table)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {/each}

  {#if reportable.length}
    <h2>{t('events.report')}</h2>
    {#each reportable as table (table.table_no)}
      <form method="post" action="?/report" class="result">
        <fieldset>
          <legend>{tableWords(table)}</legend>
          <input type="hidden" name="round" value={table.round} />
          <input type="hidden" name="table" value={table.table_no} />
          <label for="first-{table.table_no}">
            {t('events.wonBy', {who: who(table.first_id)})}
          </label>
          <input
            id="first-{table.table_no}"
            name="first"
            type="number"
            min="0"
            required
            value={table.first_wins ?? 0}
          />
          <label for="second-{table.table_no}">
            {t('events.wonBy', {who: who(table.second_id)})}
          </label>
          <input
            id="second-{table.table_no}"
            name="second"
            type="number"
            min="0"
            required
            value={table.second_wins ?? 0}
          />
          <label for="draws-{table.table_no}">{t('events.draws')}</label>
          <input
            id="draws-{table.table_no}"
            name="draws"
            type="number"
            min="0"
            required
            value={table.draws ?? 0}
          />
          <button>{t('events.record')}</button>
        </fieldset>
      </form>
    {/each}
  {/if}

  {#if running && mine}
    <h2>{t('events.judge')}</h2>
    <p>{t('events.judgeExplain')}</p>
    <form method="post" action="?/callJudge">
      <input type="hidden" name="round" value={mine.round} />
      <input type="hidden" name="table" value={mine.table_no} />
      <button>{t('events.callJudge', {table: mine.table_no})}</button>
    </form>
  {/if}

  {#if data.standings.length}
    <h2 id="standings">{t('events.standings')}</h2>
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
            <tr>
              <td class="number">{place + 1}</td>
              <th scope="row">{who(standing.user_id)}</th>
              <td class="number">{standing.points}</td>
              <td class="number">{standing.wins}</td>
              <td class="number">{standing.losses}</td>
              <td class="number">{standing.draws}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {/if}
{/if}

<style>
  .inline {
    display: inline-block;
    margin-inline-end: var(--space-1);
  }

  .registrations {
    padding: 0;
    list-style: none;
  }

  fieldset {
    margin-block: var(--space-2);
  }

  pre {
    white-space: pre-wrap;
  }
</style>
