<script lang="ts">
  import {follow, guess as readGuess, overlay as read} from './lib/backend.ts';
  import {cardName, percent} from './lib/format.ts';
  import type {Guess, Named, Overlay} from './lib/types.ts';
  import {t} from './lib/words.ts';

  let overlay = $state<Overlay | null>(null);
  let guess = $state<Guess | null>(null);

  follow(
    read,
    shown => {
      overlay = shown;
    },
    () => {
      overlay = null;
    },
  );
  // A program that gives no guess, or a publisher that does not allow one, leaves the
  // overlay without it.
  follow(
    readGuess,
    shown => {
      guess = shown;
    },
    () => {
      guess = null;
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
    {#if guess}
      <h2>{t('overlay.guess')}</h2>
      {#if guess.cards.length}
        <p>{t('overlay.guess.alike', {alike: guess.alike})}</p>
        <ul>
          {#each guess.cards as guessed (guessed.card)}
            <li>
              {t('overlay.guess.card', {
                card: name(guessed),
                opponents: guessed.opponents,
              })}
            </li>
          {/each}
        </ul>
      {:else}
        <p>{t('overlay.guess.none')}</p>
      {/if}
    {/if}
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
