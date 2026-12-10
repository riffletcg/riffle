<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Facts from '#lib/components/Facts.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Status from '#lib/components/play/Status.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {person} from '#lib/people.ts';
  import {number, t} from '#lib/words.ts';
  import {
    isKind,
    kindWords,
    noticeStates,
    type QueueEntry,
    type TakedownView,
  } from '../report/moderated.ts';
  import {noticeFacts} from '../report/facts.ts';
  import Passkey from './Passkey.svelte';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // Why each text was held.
  const held: Record<QueueEntry['reason'], MessageKey> = {
    first_texts: 'staff.held.firstTexts',
    check: 'staff.held.check',
    reports: 'staff.held.reports',
    takedown: 'staff.held.takedown',
  };

  const at = (when: string) => t('notice.at', {at: new Date(when)});

  /** What staff read of a notice beyond what its author reads: everything each side sent, and what was done. */
  function staffFacts(notice: TakedownView) {
    const facts = [
      {term: t('staff.claimantAddress'), value: notice.claimant_address},
      {term: t('staff.claimantPhone'), value: notice.claimant_phone},
      {term: t('staff.claimantEmail'), value: notice.claimant_email},
      {term: t('staff.signature'), value: notice.signature},
    ];
    if (notice.upheld_at) {
      facts.push({term: t('staff.upheldAt'), value: at(notice.upheld_at)});
    }
    if (notice.countered_at) {
      facts.push(
        {term: t('staff.counterName'), value: notice.counter_name ?? ''},
        {term: t('staff.counterAddress'), value: notice.counter_address ?? ''},
        {term: t('staff.counterPhone'), value: notice.counter_phone ?? ''},
        {
          term: t('staff.counterSignature'),
          value: notice.counter_signature ?? '',
        },
        {
          term: t('staff.forwardedAt'),
          value: notice.forwarded_at
            ? at(notice.forwarded_at)
            : t('staff.sendByHand'),
        },
      );
    }
    if (notice.court_action_at) {
      facts.push({term: t('staff.courtAt'), value: at(notice.court_action_at)});
    }
    return facts;
  }

  // Which decisions and marks the service takes for a notice in each state.
  const upholdable = (notice: TakedownView) =>
    !notice.upheld_at &&
    ['received', 'countered', 'in_court'].includes(notice.state);
  const rejectable = (notice: TakedownView) =>
    ['received', 'upheld', 'countered', 'in_court'].includes(notice.state);

  const who = (id: string | null | undefined) =>
    person(id, '', data.names ?? {});
</script>

<Head
  title={t('layout.title', {page: t('staff.title')})}
  description={t('staff.description')}
  indexed={false}
/>

<PageHeader title={t('staff.title')} subtitle={t('staff.description')} />

{#if 'passkey' in data}
  <Passkey />
{:else}
  <Callout tone="info" icon="promises" compact>
    <p>{t('staff.logged')}</p>
  </Callout>
  {#if form?.problem}
    <Refusal problem={form.problem} />
  {/if}
  <p role="status" class="told">
    {#if form?.decided}
      <Status tone="good">
        {t('staff.decided', {decision: form.decided})}
      </Status>
    {:else if form && 'upheld' in form}
      <Status tone="good">
        {t('staff.noticeDecided', {upheld: form.upheld ? 'yes' : 'no'})}
      </Status>
    {:else if form?.marked}
      <Status tone="good">
        {t('staff.noticeMarked', {mark: form.marked})}
      </Status>
    {/if}
  </p>

  <Panel title={t('staff.queue')} id="queue" flush>
    {#if data.queue.length}
      <ul aria-labelledby="queue" class="rows">
        {#each data.queue as entry (entry.entry_id)}
          <li>
            <div class="top">
              <h3>
                {t('staff.entry', {
                  thing: t(kindWords(entry.kind)),
                  author: who(entry.author_id),
                })}
              </h3>
              <Badge tone="warning">{t(held[entry.reason])}</Badge>
            </div>
            <p class="small">
              {t('staff.heldAt', {at: new Date(entry.created_at)})}
              {#if entry.score !== null && entry.score !== undefined}
                {t('staff.score', {score: number(entry.score)})}
              {/if}
            </p>
            <blockquote><bdi>{entry.text}</bdi></blockquote>
            <div class="actions">
              <form method="post" action="?/decide" use:enhance>
                <input type="hidden" name="entry" value={entry.entry_id} />
                <button name="decision" value="approve">
                  {t('staff.approve')}
                </button>
                <button name="decision" value="remove" class="danger">
                  {t('staff.remove')}
                </button>
              </form>
              {#if isKind(entry.kind)}
                <a
                  href={resolve(
                    `/staff/reports?${new URLSearchParams({kind: entry.kind, id: entry.target_id})}`,
                  )}
                >
                  {t('staff.reports')}
                </a>
              {/if}
              <a
                href={resolve('/staff/accounts/[user]', {
                  user: entry.author_id,
                })}
              >
                {t('staff.closeAccount')}
              </a>
            </div>
          </li>
        {/each}
      </ul>
      {#if data.queueNext}
        <p class="more">
          <a
            href={resolve(
              `/staff?${new URLSearchParams({queue: data.queueNext})}`,
            )}
          >
            {t('staff.more')}
          </a>
        </p>
      {/if}
    {:else}
      <div class="inside">
        <EmptyState title={t('staff.queueEmpty')} icon="check" />
      </div>
    {/if}
  </Panel>

  <Panel title={t('staff.notices')} id="notices" flush>
    {#if data.notices.length}
      <ul aria-labelledby="notices" class="rows">
        {#each data.notices as notice (notice.takedown_id)}
          <li>
            <div class="top">
              <h3>
                {t('staff.notice', {
                  claimant: notice.claimant_name,
                  thing: t(kindWords(notice.kind)),
                  author: who(notice.author_id),
                })}
              </h3>
              <Badge tone={notice.state === 'received' ? 'warning' : 'info'}>
                {t(noticeStates[notice.state])}
              </Badge>
            </div>
            <Facts facts={[...noticeFacts(notice), ...staffFacts(notice)]} />
            <div class="actions">
              <form method="post" action="?/decideNotice" use:enhance>
                <input type="hidden" name="notice" value={notice.takedown_id} />
                {#if upholdable(notice)}
                  <button name="upheld" value="yes" class="danger">
                    {t('staff.uphold')}
                  </button>
                {/if}
                {#if rejectable(notice)}
                  <button name="upheld" value="no">{t('staff.reject')}</button>
                {/if}
              </form>
              {#if notice.state === 'countered' || (notice.countered_at && !notice.forwarded_at)}
                <form method="post" action="?/markNotice" use:enhance>
                  <input
                    type="hidden"
                    name="notice"
                    value={notice.takedown_id}
                  />
                  {#if notice.countered_at && !notice.forwarded_at}
                    <button name="mark" value="forwarded" class="quiet">
                      {t('staff.markForwarded')}
                    </button>
                  {/if}
                  {#if notice.state === 'countered'}
                    <button name="mark" value="court-action" class="quiet">
                      {t('staff.markCourt')}
                    </button>
                  {/if}
                </form>
              {/if}
              {#if notice.author_id}
                <a
                  href={resolve('/staff/accounts/[user]', {
                    user: notice.author_id,
                  })}
                >
                  {t('staff.closeAccount')}
                </a>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if data.noticesNext}
        <p class="more">
          <a
            href={resolve(
              `/staff?${new URLSearchParams({notices: data.noticesNext})}`,
            )}
          >
            {t('staff.more')}
          </a>
        </p>
      {/if}
    {:else}
      <div class="inside">
        <EmptyState title={t('staff.noticesEmpty')} icon="check" />
      </div>
    {/if}
  </Panel>
{/if}

<style>
  .told:not(:has(*)) {
    display: none;
  }

  .rows {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows > li {
    margin: 0;
    padding: var(--space-2);
  }

  .rows > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-0-5) var(--space-2);
  }

  h3 {
    margin: 0;
    font-size: var(--size-text);
  }

  blockquote {
    margin: 0 0 var(--space-1-5);
    padding-inline-start: var(--space-1-5);
    border-inline-start: 0.1875rem solid var(--color-tint-strong);
    white-space: pre-wrap;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
  }

  form {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    margin: 0;
  }

  .more,
  .inside {
    margin: 0;
    padding: var(--space-2);
  }
</style>
