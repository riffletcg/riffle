<!--
  Who registered for an event, and the list each submitted, as its organiser
  and its judges check them, each list with a link to report it. While the
  event is open, the organiser enters a player who has no account, and takes
  the entry back.
-->
<script lang="ts">
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Fields from '#lib/components/play/Fields.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import {
    entered,
    type Registration,
    type When,
    type Who,
  } from '#lib/events.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../report/moderated.ts';
  import Entries from './Entries.svelte';

  interface Props {
    registrations: Registration[];
    me: string;
    /** The organiser, whose words an entered player's name and list are. */
    organiserId: string;
    /** Whether the reader organises the event, and not only judges it. */
    organiser: boolean;
    /** Whether the event is open, when entries are made and taken back. */
    open: boolean;
    who: Who;
    said: When;
  }

  const {registrations, me, organiserId, organiser, open, who, said}: Props =
    $props();

  // A list's author is its player, or the organiser for a player they entered.
  const authorOf = (entry: Registration) =>
    entered(entry) ? organiserId : entry.user_id;
</script>

<Panel title={t('events.registrations')} id="registrations">
  {#if !organiser}
    <p class="small">{t('events.readsLogged')}</p>
  {/if}
  {#if registrations.length}
    <Entries labelledby="registrations">
      {#each registrations as entry (entry.user_id)}
        <li>
          <p>
            <strong>{who(entry.user_id)}</strong>
            <span class="small">
              {t('events.registeredAt', {when: said(entry.registered_at)})}
            </span>
          </p>
          {#if !entry.deleted}
            <p>
              <Status tone={entry.submitted_at ? 'good' : 'neutral'}>
                {entry.submitted_at
                  ? t('events.submittedAt', {
                      when: said(entry.submitted_at),
                      locked: entry.locked_at ? 'yes' : 'no',
                    })
                  : t('events.noList')}
              </Status>
            </p>
          {/if}
          {#if entry.list_text}
            <details open>
              <summary>
                {t('events.listOf', {who: who(entry.user_id, 'inside')})}
              </summary>
              <pre><bdi>{entry.list_text}</bdi></pre>
            </details>
            {#if entry.list_shown_id && authorOf(entry) !== me}
              <!-- eslint-disable svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
              <a
                class="small"
                href={reportHref(
                  {kind: 'events.list', id: entry.list_shown_id},
                  authorOf(entry),
                )}
              >
                {t('events.reportList', {who: who(entry.user_id, 'inside')})}
              </a>
              <!-- eslint-enable svelte/no-navigation-without-resolve -->
            {/if}
          {/if}
          {#if organiser && open && entered(entry)}
            <form method="post" action="?/unenter">
              <input type="hidden" name="player" value={entry.user_id} />
              <button class="quiet">
                {t('events.unenter', {who: who(entry.user_id, 'inside')})}
              </button>
            </form>
          {/if}
        </li>
      {/each}
    </Entries>
  {:else}
    <EmptyState title={t('events.noneRegistered')} icon="events" />
  {/if}
  {#if organiser && open}
    <form method="post" action="?/enter" class="enter" aria-labelledby="enter">
      <h3 id="enter">{t('events.enter')}</h3>
      <p class="small">{t('events.enterExplain')}</p>
      <Fields>
        <div class="wide">
          <label for="enter-name">{t('events.enterName')}</label>
          <input
            id="enter-name"
            name="name"
            maxlength="100"
            autocomplete="off"
            required
          />
        </div>
        <div class="wide">
          <label for="enter-list">{t('events.enterList')}</label>
          <textarea id="enter-list" name="text" maxlength="100000" required
          ></textarea>
        </div>
      </Fields>
      <button>{t('events.enterIt')}</button>
    </form>
  {/if}
</Panel>

<style>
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

  form {
    margin-block-start: var(--space-1);
  }

  .enter {
    margin-block-start: var(--space-2);
    padding-block-start: var(--space-1-5);
    border-block-start: 0.0625rem solid var(--color-line);
  }

  h3 {
    margin-block: 0 var(--space-0-5);
    font-size: var(--size-text);
  }
</style>
