<!-- Where a list is written: its game, kind, format, and name, its text, and a format of the reader's own written as data. -->
<script lang="ts">
  import {games, type Game} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {kinds, ownFormat, type Kind} from '#lib/lists.ts';
  import {t} from '#lib/words.ts';
  import Panel from '../Panel.svelte';

  interface Props {
    game: Game;
    kind: Kind;
    format: string;
    name: string;
    text: string;
    /** The format document a list is checked against when the format is the reader's own. */
    document: string;
    /** The formats each game's lists can be checked against. */
    formats: Record<string, Array<{id: string; name: string}>>;
    /** Called when another game is chosen. */
    onchoosegame: () => void;
    /** Called when the text is changed by hand. */
    onedit: () => void;
  }

  // A component's props are read in one destructuring, which binding makes `let`.
  /* eslint-disable prefer-const */
  let {
    game = $bindable(),
    kind = $bindable(),
    format = $bindable(),
    name = $bindable(),
    text = $bindable(),
    document = $bindable(),
    formats,
    onchoosegame,
    onedit,
  }: Props = $props();
  /* eslint-enable prefer-const */

  const kindWords: Record<Kind, MessageKey> = {
    deck: 'lists.kind.deck',
    army: 'lists.kind.army',
    cube: 'lists.kind.cube',
  };
</script>

<Panel title={t('lists.write')}>
  <form class="settings" onsubmit={event => event.preventDefault()}>
    <div class="fields">
      <div>
        <label for="game">{t('collection.game')}</label>
        <select id="game" bind:value={game} onchange={onchoosegame}>
          {#each Object.keys(games) as each (each)}
            <option value={each}>{t(games[each as Game].name)}</option>
          {/each}
        </select>
      </div>
      <div>
        <label for="kind">{t('lists.kind')}</label>
        <select id="kind" bind:value={kind}>
          {#each kinds as each (each)}
            <option value={each}>{t(kindWords[each])}</option>
          {/each}
        </select>
      </div>
      <div>
        <label for="format">{t('lists.format')}</label>
        <select id="format" bind:value={format}>
          <option value="">{t('lists.noFormat')}</option>
          {#each formats[game] ?? [] as each (each.id)}
            <option value={each.id}>{each.name}</option>
          {/each}
          <option value={ownFormat}>{t('lists.ownFormat')}</option>
        </select>
      </div>
      <div>
        <label for="name">{t('lists.name')}</label>
        <input id="name" autocomplete="off" bind:value={name} />
      </div>
    </div>
    {#if format === ownFormat}
      <label for="document">{t('lists.formatDocument')}</label>
      <p id="document-help" class="small">{t('lists.formatDocumentHelp')}</p>
      <textarea
        id="document"
        class="document"
        aria-describedby="document-help"
        spellcheck="false"
        bind:value={document}></textarea>
    {/if}
    <label for="text">{t('lists.text')}</label>
    <p id="text-help" class="small">{t('lists.textHelp')}</p>
    <textarea
      id="text"
      aria-describedby="text-help"
      bind:value={text}
      oninput={onedit}
      spellcheck="false"></textarea>
  </form>
</Panel>

<style>
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 11rem), 1fr));
    gap: 0 var(--space-2);
  }

  .settings textarea {
    min-block-size: 22rem;
    max-inline-size: none;
  }

  .settings .document {
    min-block-size: 12rem;
    font-family: var(--font-mono);
  }

  .settings :is(input, select) {
    max-inline-size: none;
  }
</style>
