<!-- A deck's figures as tiles: its main deck, its sideboard, its lands, and its mean value on the curve. -->
<script lang="ts">
  import type {Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import Stats, {type Stat} from '../Stats.svelte';
  import {measures, type summarize} from '#lib/deck.ts';

  interface Props {
    game: Game;
    summary: ReturnType<typeof summarize>;
    /** The sideboard's cards, when the deck has one. */
    sideboard?: number;
  }

  const {game, summary, sideboard}: Props = $props();

  const stats = $derived<Stat[]>([
    {label: t('deck.stat.main'), value: summary.cards},
    ...(sideboard === undefined
      ? []
      : [{label: t('deck.stat.sideboard'), value: sideboard}]),
    ...(summary.lands
      ? [{label: t('deck.stat.lands'), value: summary.lands}]
      : []),
    ...(summary.average === undefined
      ? []
      : [
          {
            label: t(measures[game].average),
            value: summary.average,
            note: summary.lands ? t('deck.noLands') : undefined,
          },
        ]),
  ]);
</script>

<Stats {stats} />
