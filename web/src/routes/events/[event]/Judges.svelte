<!-- An event's judges: the organiser appoints members of the group and stops them judging. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import type {Judge, Who} from '#lib/events.ts';
  import {t} from '#lib/words.ts';
  import Entries from './Entries.svelte';

  interface Props {
    judges: Judge[];
    /** The members the organiser may appoint; none when the reader is a judge and not the organiser. */
    appointable: string[];
    organiser: boolean;
    who: Who;
  }

  const {judges, appointable, organiser, who}: Props = $props();
</script>

<Panel title={t('events.judges')} id="judges">
  {#if organiser}
    <p class="small">{t('events.judgesExplain')}</p>
  {:else}
    <p class="small">{t('events.youJudge')}</p>
  {/if}
  {#if judges.length}
    <Entries labelledby="judges">
      {#each judges as judge (judge.user_id)}
        <li class="judge">
          <span>{who(judge.user_id)}</span>
          {#if organiser}
            <form method="post" action="?/dismiss">
              <input type="hidden" name="member" value={judge.user_id} />
              <button class="quiet">
                {t('events.dismiss', {who: who(judge.user_id, 'inside')})}
              </button>
            </form>
          {/if}
        </li>
      {/each}
    </Entries>
  {:else}
    <p class="small">{t('events.noJudges')}</p>
  {/if}
  {#if organiser}
    {#if appointable.length}
      <form method="post" action="?/appoint" class="appoint">
        <div class="grow">
          <label for="member">{t('events.appointWho')}</label>
          <select id="member" name="member" required>
            {#each appointable as member (member)}
              <option value={member}>{who(member)}</option>
            {/each}
          </select>
        </div>
        <button>{t('events.appoint')}</button>
      </form>
    {:else}
      <p class="small">{t('events.everyoneJudges')}</p>
    {/if}
  {/if}
</Panel>

<style>
  .judge {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-1) var(--space-2);
  }

  .appoint {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--space-1) var(--space-2);
    margin-block-start: var(--space-2);
  }

  .appoint select {
    margin: 0;
  }

  .grow {
    flex: 1 1 12rem;
  }
</style>
