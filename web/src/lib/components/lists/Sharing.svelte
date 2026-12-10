<!-- Who may read a saved list, and the secret links that open it for someone without an account. -->
<script lang="ts">
  import {enhance} from '$app/forms';
  import {page} from '$app/state';
  import type {MessageKey} from '#lib/i18n.ts';
  import {
    linkPath,
    visibilities,
    type ListRow,
    type Visibility,
  } from '#lib/lists.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import Message from '../Message.svelte';
  import Refusal from '../Refusal.svelte';

  interface Props {
    listId: string;
    /** What the local database keeps of the list, once it keeps anything. */
    row?: ListRow;
    /** The groups the account is in, which a list can be shared with. */
    groups: Array<{group_id: string; name: string}>;
    /** What the last link form was answered with. */
    answer?: {token?: string; unlinked?: boolean; problem?: Problem} | null;
    /** Changes who may read the list, and says why not when it cannot. */
    onshare: (
      visibility: Visibility,
      group?: string,
    ) => Promise<Problem | undefined>;
  }

  const {listId, row, groups, answer, onshare}: Props = $props();

  const words: Record<Visibility, MessageKey> = {
    private: 'lists.visibility.private',
    link: 'lists.visibility.link',
    group: 'lists.visibility.group',
    public: 'lists.visibility.public',
  };

  // The page draws this anew for each list, so the choice starts as the list's own.
  // svelte-ignore state_referenced_locally
  let visibility = $state<Visibility>(row?.visibility ?? 'private');
  // svelte-ignore state_referenced_locally
  let group = $state(row?.group_id ?? groups[0]?.group_id ?? '');
  let said = $state('');
  let refused = $state<Problem>();

  const linked = $derived(
    row?.visibility === 'link' || row?.visibility === 'public',
  );

  async function share(event: SubmitEvent) {
    event.preventDefault();
    said = '';
    refused = await onshare(
      visibility,
      visibility === 'group' ? group : undefined,
    );
    if (!refused) {
      said = t('lists.shared');
    }
  }
</script>

<h3 id="sharing">{t('lists.sharing')}</h3>
<form class="share" aria-labelledby="sharing" onsubmit={share}>
  <div>
    <label for="visibility">{t('lists.visibility')}</label>
    <select
      id="visibility"
      aria-describedby="visibility-help"
      bind:value={visibility}
    >
      {#each visibilities as each (each)}
        <option value={each} disabled={each === 'group' && !groups.length}>
          {t(words[each])}
        </option>
      {/each}
    </select>
  </div>
  {#if visibility === 'group'}
    <div>
      <label for="share-group">{t('lists.shareGroup')}</label>
      <select id="share-group" bind:value={group}>
        {#each groups as each (each.group_id)}
          <option value={each.group_id}>{each.name}</option>
        {/each}
      </select>
    </div>
  {/if}
  <p id="visibility-help" class="small">
    <Message id="lists.visibilityHelp" />
    {#if visibility !== 'private'}
      {t('lists.versionsShared')}
    {/if}
  </p>
  <button>{t('lists.share')}</button>
</form>
<p role="status" class="small">{said}</p>
{#if refused}
  <Refusal problem={refused} />
{/if}

{#if linked}
  <div class="links">
    <form method="post" action="?/link" use:enhance>
      <input type="hidden" name="list" value={listId} />
      <button>{t('lists.makeLink')}</button>
    </form>
    <form method="post" action="?/unlink" use:enhance>
      <input type="hidden" name="list" value={listId} />
      <button class="quiet">{t('lists.unlink')}</button>
    </form>
  </div>
{/if}
{#if answer?.token}
  <label for="link">{t('lists.link')}</label>
  <input
    id="link"
    readonly
    aria-describedby="link-once"
    value={new URL(linkPath(answer.token), page.url.origin).href}
  />
  <p id="link-once" class="small">{t('lists.linkOnce')}</p>
{:else if answer?.unlinked}
  <p class="small">{t('lists.unlinked')}</p>
{/if}
{#if answer?.problem}
  <Refusal problem={answer.problem} />
{/if}

<style>
  .share {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr));
    gap: 0 var(--space-2);
    align-items: end;
  }

  .share p,
  .share button {
    grid-column: 1 / -1;
    justify-self: start;
  }

  .links {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin-block-end: var(--space-1-5);
  }

  #link {
    max-inline-size: none;
  }
</style>
