<!-- A list kept with the account: saving a new version, its versions, who may read it, submitting it to an event, and the account's other lists, those with the fewest cards to buy first. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import type {GroupEvent} from '#lib/events.ts';
  import type {ListRow, SavedVersion, Visibility} from '#lib/lists.ts';
  import type {Problem} from '#lib/problems.ts';
  import type {Account, Shown, Standing} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Panel from '../Panel.svelte';
  import Refusal from '../Refusal.svelte';
  import SignedOut from '../SignedOut.svelte';
  import Unlock from '../Unlock.svelte';
  import Sharing from './Sharing.svelte';
  import Versions from './Versions.svelte';

  interface Props {
    account?: Account;
    /** Whether this tab holds the account's keys. */
    open: boolean;
    standing?: Standing;
    text: string;
    listId?: string;
    /** The open list's versions, newest first. */
    versions: Shown<SavedVersion>[];
    /** The version open in the editor, which submitting shares. */
    shared?: Shown<SavedVersion>;
    /** Each of the account's lists, with the cards it lacks where they are known. */
    lists: Array<{version: Shown<SavedVersion>; toBuy?: number}>;
    row?: ListRow;
    groups: Array<{group_id: string; name: string}>;
    events: GroupEvent[];
    answer?: {token?: string; unlinked?: boolean; problem?: Problem} | null;
    onunlocked: () => void;
    onsave: () => void;
    onopen: (version: Shown<SavedVersion>) => void;
    onshare: (
      visibility: Visibility,
      group?: string,
    ) => Promise<Problem | undefined>;
  }

  const {
    account,
    open,
    standing,
    text,
    listId,
    versions,
    shared,
    lists,
    row,
    groups,
    events,
    answer,
    onunlocked,
    onsave,
    onopen,
    onshare,
  }: Props = $props();

  // The event a list is submitted to, the first still open unless another is chosen.
  let entered = $derived(events[0]?.event_id ?? '');
</script>

<Panel title={t('lists.saving')}>
  {#if !account}
    <SignedOut icon="lists" title={t('lists.signedOut')} />
  {:else if !open}
    <Unlock {account} {onunlocked} />
  {:else}
    <button type="button" disabled={!text.trim()} onclick={onsave}>
      {t('lists.save')}
    </button>
    {#if standing?.state === 'erased'}
      <p>{t('collection.erased')}</p>
    {:else if standing?.queued}
      <p>{t('collection.queued', {queued: standing.queued})}</p>
    {/if}
    {#if standing?.refused}
      <Refusal problem={standing.refused} />
    {/if}
    {#if versions.length}
      <Versions {versions} {onopen} />
    {/if}
    {#if listId && versions.length}
      {#key listId}
        <Sharing {listId} {row} {groups} {answer} {onshare} />
      {/key}
    {/if}
    {#if shared && events.length}
      <h3 id="submit-heading">{t('events.submitHeading')}</h3>
      <p id="submit-help" class="small">{t('events.submitHelp')}</p>
      <!-- A plain form, so the browser goes on to the event's page and its answer. -->
      <form
        method="post"
        aria-labelledby="submit-heading"
        action={entered &&
          `${resolve('/events/[event]', {event: entered})}?/submit`}
      >
        <input type="hidden" name="list" value={shared.record.list_id} />
        <input type="hidden" name="version" value={shared.id} />
        <input type="hidden" name="text" value={shared.record.text} />
        <label for="event">{t('events.submitTo')}</label>
        <select id="event" bind:value={entered} aria-describedby="submit-help">
          {#each events as each (each.event_id)}
            <option value={each.event_id}>{each.name}</option>
          {/each}
        </select>
        <!-- The box's own margin spaces it from its words, so no space starts the label's text. -->
        <label>
          <input
            type="checkbox"
            name="share"
            value="yes"
            required
            aria-describedby="submit-help"
          />{t('events.shareVersion', {
            saved: new Date(shared.record.saved_at),
          })}
        </label>
        <button>{t('events.submit')}</button>
      </form>
    {/if}
    {#if lists.length}
      <h3 id="mine">{t('lists.saved.heading')}</h3>
      <p class="small">{t('lists.saved.order')}</p>
      <ul class="mine" aria-labelledby="mine">
        {#each lists as list (list.version.record.list_id)}
          <li>
            <button
              type="button"
              class="quiet"
              onclick={() => onopen(list.version)}
            >
              {list.version.record.name}
            </button>
            {#if list.toBuy !== undefined}
              <span class="small">{t('lists.toBuy', {count: list.toBuy})}</span>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</Panel>

<style>
  .mine {
    max-inline-size: none;
    padding: 0;
    list-style: none;
  }

  .mine li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    margin: 0;
    padding-block: var(--space-0-5);
  }
</style>
