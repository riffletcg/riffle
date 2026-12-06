<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import {eventKinds, eventStates} from '#lib/events.ts';
  import {games as named, isGame} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();
</script>

<Head
  title={t('layout.title', {page: t('events.title')})}
  description={t('events.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

<h1>{t('events.title')}</h1>
<p>{t('events.intro')}</p>
{#if !data.me}
  <p><Message id="events.signedOut" /></p>
{:else}
  <h2 id="events">{t('events.yours')}</h2>
  {#if data.events.length}
    <Scrolling labelledby="events">
      <table aria-labelledby="events">
        <thead>
          <tr>
            <th scope="col">{t('events.name')}</th>
            <th scope="col">{t('events.game')}</th>
            <th scope="col">{t('events.format')}</th>
            <th scope="col">{t('events.kind')}</th>
            <th scope="col">{t('events.starts')}</th>
            <th scope="col">{t('events.state')}</th>
            <th scope="col" class="number">{t('events.registered')}</th>
          </tr>
        </thead>
        <tbody>
          {#each data.events as each (each.event_id)}
            <tr>
              <th scope="row">
                <a href={resolve('/events/[event]', {event: each.event_id})}>
                  <bdi>{each.name}</bdi>
                </a>
              </th>
              <td>
                {isGame(each.game_id)
                  ? t(named[each.game_id].name)
                  : each.game_id}
              </td>
              <td><bdi>{each.format}</bdi></td>
              <td>{t(eventKinds[each.kind] ?? 'events.kind.other')}</td>
              <td>{t('events.at', {at: new Date(each.starts_at)})}</td>
              <td>{t(eventStates[each.state] ?? 'events.state.open')}</td>
              <td class="number">{each.registered}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </Scrolling>
  {:else}
    <p>{t('events.none')}</p>
  {/if}

  <h2>{t('events.hold')}</h2>
  <p role="status">
    {#if form?.held}
      {t('events.heldIt')}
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
      <label for="group">{t('events.group')}</label>
      <select id="group" name="group" required>
        {#each data.groups as group (group.group_id)}
          <option value={group.group_id}>{group.name}</option>
        {/each}
      </select>
      <label for="name">{t('events.name')}</label>
      <input id="name" name="name" maxlength="200" required />
      <label for="game">{t('events.game')}</label>
      <select id="game" name="game">
        {#each data.games as game (game)}
          <option value={game}>{t(named[game].name)}</option>
        {/each}
      </select>
      <label for="format">{t('events.format')}</label>
      <input id="format" name="format" required />
      <label for="kind">{t('events.kind')}</label>
      <select id="kind" name="kind">
        {#each Object.entries(eventKinds) as [kind, words] (kind)}
          <option value={kind}>{t(words)}</option>
        {/each}
      </select>
      <label for="starts">{t('events.startsUtc')}</label>
      <input id="starts" name="starts" type="datetime-local" required />
      <button>{t('events.holdIt')}</button>
    </form>
  {:else}
    <p>{t('events.noGroups')}</p>
  {/if}
{/if}
