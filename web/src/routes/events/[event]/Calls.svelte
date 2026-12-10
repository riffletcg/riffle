<!-- The judge calls of an event, for its organiser and its judges, each resolved with a few words. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import type {JudgeCall, When, Who} from '#lib/events.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../report/moderated.ts';
  import Entries from './Entries.svelte';

  interface Props {
    calls: JudgeCall[];
    me: string;
    who: Who;
    said: When;
  }

  const {calls, me, who, said}: Props = $props();

  const rulingHref = (call: JudgeCall) =>
    reportHref(
      {kind: 'events.ruling', id: call.call_id},
      call.resolved_by ?? undefined,
    );

  const resolved = (call: JudgeCall) =>
    call.resolution
      ? t('events.resolvedAs', {
          who: who(call.resolved_by, 'inside'),
          resolution: call.resolution,
        })
      : t('events.rulingHeld', {who: who(call.resolved_by, 'inside')});
</script>

<Panel title={t('events.calls')} id="calls">
  {#if calls.length}
    <Entries labelledby="calls">
      {#each calls as call (call.call_id)}
        <li>
          <p>
            {t('events.calledAt', {
              who: who(call.caller_id),
              table: call.table_no,
              round: call.round,
              when: said(call.called_at),
            })}
            <strong class:open={!call.resolved_at}>
              {call.resolved_at ? resolved(call) : t('events.unresolved')}
            </strong>
          </p>
          {#if call.resolution && call.resolved_by && call.resolved_by !== me}
            <p class="small">
              <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
              <a href={rulingHref(call)}>
                {t('events.reportRuling', {table: call.table_no})}
              </a>
            </p>
          {/if}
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
                  maxlength="2000"
                  required
                />
              </div>
              <button>{t('events.resolve')}</button>
            </form>
          {/if}
        </li>
      {/each}
    </Entries>
  {:else}
    <p class="small">{t('events.noCalls')}</p>
  {/if}
</Panel>

<style>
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
</style>
