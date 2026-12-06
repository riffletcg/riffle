<script lang="ts">
  import {follow, overlay as read} from './lib/backend.ts';
  import {cardName, percent} from './lib/format.ts';
  import type {Named, Overlay} from './lib/types.ts';
  import {t} from './lib/words.ts';

  let overlay = $state<Overlay | null>(null);

  follow(
    read,
    shown => {
      overlay = shown;
    },
    () => {
      overlay = null;
    },
  );

  const name = (card: Named) => cardName(card.card, {[card.card]: card.name});
  const names = (cards: Named[]) => cards.map(name).join(', ');
</script>

{#if overlay?.state === 'game'}
  <main class="panel" aria-label={t('overlay.name')}>
    <h1>{t('overlay.game', {game: overlay.game})}</h1>
    <p>
      {#if overlay.turn !== null && overlay.on_the_play !== null}
        {t('overlay.turn', {
          turn: overlay.turn,
          seat: overlay.on_the_play ? t('matches.first') : t('matches.second'),
        })}.
      {/if}
      {t('overlay.seen', {cards: overlay.cards_seen})}
    </p>
    <table>
      <caption>{t('overlay.deck')}</caption>
      <thead>
        <tr>
          <th scope="col">{t('overlay.card')}</th>
          <th scope="col" class="number">{t('overlay.copies')}</th>
          <th scope="col" class="number">{t('overlay.chance')}</th>
        </tr>
      </thead>
      <tbody>
        {#each overlay.deck as line (line.card)}
          <tr>
            <th scope="row">{name(line)}</th>
            <td class="number">{line.copies}</td>
            <td class="number">
              {line.seen_by_now === null ? '' : percent(line.seen_by_now)}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <h2>{t('overlay.opponent')}</h2>
    <p>
      {overlay.opponent.length
        ? names(overlay.opponent)
        : t('overlay.opponent.none')}
    </p>
  </main>
{:else if overlay?.state === 'draft'}
  <main class="panel" aria-label={t('overlay.name')}>
    <h1>{t('overlay.draft', {pack: overlay.pack, pick: overlay.pick})}</h1>
    <h2>{t('overlay.shown')}</h2>
    <p>{names(overlay.shown)}</p>
    <h2>{t('overlay.taken')}</h2>
    <p>{overlay.taken.length ? names(overlay.taken) : t('drafts.not_yet')}</p>
  </main>
{/if}
