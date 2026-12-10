<!-- The fields of an event's plan, its Swiss rounds and its top cut: as the organiser decided them, filled in with what the game's rules recommend while there is no plan, or else left empty. The plan is each field's default, so what the reader types, even before the page's scripts start, is never overwritten. -->
<script lang="ts">
  import {plannable, type RecommendedPlan} from '#lib/events.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    rounds?: number | null;
    cut?: number | null;
    /** What the game's tournament rules recommend for the players registered, while there is no plan. */
    recommended?: RecommendedPlan;
  }

  const {rounds, cut, recommended}: Props = $props();
</script>

<div>
  <label for="plan-rounds">{t('events.swissRounds')}</label>
  <input
    id="plan-rounds"
    name="rounds"
    type="number"
    min="1"
    max={plannable.rounds}
    defaultValue={rounds ?? recommended?.swiss_rounds ?? ''}
    aria-describedby="plan-help"
  />
</div>
<div>
  <label for="plan-cut">{t('events.topCut')}</label>
  <input
    id="plan-cut"
    name="cut"
    type="number"
    min={plannable.cutLeast}
    max={plannable.cutMost}
    defaultValue={cut ?? recommended?.top_cut ?? ''}
    aria-describedby="plan-help"
  />
</div>
<p id="plan-help" class="small wide">
  {t('events.planHelp')}
  {#if recommended}
    {t('events.planRecommended', {players: recommended.players})}
  {/if}
</p>
