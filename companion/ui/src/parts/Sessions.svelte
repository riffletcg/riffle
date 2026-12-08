<script lang="ts">
  import {rateCell, when} from '../lib/format.ts';
  import type {View} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const latest = $derived(view.sessions[0]?.streak);
</script>

<section id="sessions" aria-labelledby="sessions-heading">
  <h2 id="sessions-heading">{t('sessions.heading')}</h2>
  {#if view.sessions.length === 0}
    <p>{t('sessions.none')}</p>
  {:else}
    {#if latest}
      <p role="status">
        {t('sessions.streak', {
          won: String(latest.won),
          matches: latest.matches,
        })}
      </p>
    {/if}
    <Wide caption={t('sessions.caption')}>
      <thead>
        <tr>
          <th scope="col">{t('sessions.when')}</th>
          <th scope="col">{t('sessions.matches')}</th>
          <th scope="col">{t('sessions.games')}</th>
          <th scope="col">{t('sessions.wins')}</th>
          <th scope="col">{t('sessions.losses')}</th>
        </tr>
      </thead>
      <tbody>
        {#each view.sessions as session (session.began)}
          <tr>
            <th scope="row">{when(session.began)}</th>
            <td>{rateCell(session.matches)}</td>
            <td>{session.games}</td>
            <td>{session.longest_wins}</td>
            <td>{session.longest_losses}</td>
          </tr>
        {/each}
      </tbody>
    </Wide>
    <p class="explain">{t('sessions.explain')}</p>
  {/if}
</section>
