<script lang="ts">
  import {cardName, when} from '../lib/format.ts';
  import type {View} from '../lib/types.ts';
  import {t} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  const cards = (cards: number[]) =>
    cards.map(card => cardName(card, view.names)).join(', ');
</script>

<section id="drafts" aria-labelledby="drafts-heading">
  <h2 id="drafts-heading">{t('drafts.heading')}</h2>
  {#each view.drafts as draft, index (index)}
    <Wide
      caption={t('drafts.caption', {
        event: draft.event,
        when: when(draft.seen_at),
      })}
    >
      <thead>
        <tr>
          <th scope="col">{t('drafts.pack')}</th>
          <th scope="col">{t('drafts.pick')}</th>
          <th scope="col">{t('drafts.taken')}</th>
          <th scope="col">{t('drafts.shown')}</th>
        </tr>
      </thead>
      <tbody>
        {#each draft.picks as pick (`${pick.pack}/${pick.pick}`)}
          <tr>
            <td>{pick.pack}</td>
            <td>{pick.pick}</td>
            <td>
              {pick.picked.length ? cards(pick.picked) : t('drafts.not_yet')}
            </td>
            <td>
              {pick.shown?.length ? cards(pick.shown) : t('drafts.not_logged')}
            </td>
          </tr>
        {/each}
      </tbody>
    </Wide>
    {#if draft.laps.length}
      <Wide caption={t('drafts.laps')}>
        <thead>
          <tr>
            <th scope="col">{t('drafts.lap.what')}</th>
            <th scope="col">{t('drafts.wheeled')}</th>
            <th scope="col">{t('drafts.taken_by_others')}</th>
          </tr>
        </thead>
        <tbody>
          {#each draft.laps as lap (`${lap.pack}/${lap.back_at}`)}
            <tr>
              <th scope="row">
                {t('drafts.lap', {
                  pack: lap.pack,
                  seen: lap.seen_at,
                  back: lap.back_at,
                })}
              </th>
              <td>{cards(lap.wheeled)}</td>
              <td>{cards(lap.taken_by_others)}</td>
            </tr>
          {/each}
        </tbody>
      </Wide>
      <p class="explain">{t('drafts.laps.explain')}</p>
    {/if}
  {:else}
    <p>{t('drafts.none')}</p>
  {/each}
</section>
