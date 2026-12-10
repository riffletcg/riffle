<!-- An event's standings, best first, by its game's tournament rules, with the reader's own row marked, and what kept them from being worked out. -->
<script lang="ts">
  import Panel from '#lib/components/Panel.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import Scrolling from '#lib/components/Scrolling.svelte';
  import type {Standing, Who} from '#lib/events.ts';
  import type {Problem} from '#lib/problems.ts';
  import {number, t} from '#lib/words.ts';

  interface Props {
    standings: Standing[];
    /** What kept the standings from being worked out, such as a game whose rules Riffle does not know. */
    problems?: Problem[];
    me: string;
    who: Who;
  }

  const {standings, problems = [], me, who}: Props = $props();
</script>

<Panel title={t('events.standings')} id="standings" flush>
  {#if problems.length}
    <Refusal problem={problems} alert={false} />
  {/if}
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
        {#each standings as standing (standing.user_id)}
          <tr class:you={standing.user_id === me}>
            <td class="number strong">{number(standing.place)}</td>
            <th scope="row">{who(standing.user_id)}</th>
            <td class="number strong">{number(standing.points)}</td>
            <td class="number">{number(standing.wins)}</td>
            <td class="number">{number(standing.losses)}</td>
            <td class="number">{number(standing.draws)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </Scrolling>
</Panel>

<style>
  .strong {
    font-weight: 650;
  }

  .you > * {
    background: var(--color-tint);
  }
</style>
