<script lang="ts">
  import {follow, view as read} from './lib/backend.ts';
  import type {View} from './lib/types.ts';
  import {t, type MessageKey} from './lib/words.ts';
  import Cards from './parts/Cards.svelte';
  import Collection from './parts/Collection.svelte';
  import Crafting from './parts/Crafting.svelte';
  import Drafts from './parts/Drafts.svelte';
  import Matches from './parts/Matches.svelte';
  import Privacy from './parts/Privacy.svelte';
  import Rates from './parts/Rates.svelte';
  import Sessions from './parts/Sessions.svelte';
  import Status from './parts/Status.svelte';

  let view = $state<View | null>(null);
  let failed = $state<string | null>(null);

  follow(
    read,
    shown => {
      view = shown;
      failed = null;
    },
    reason => {
      failed = reason;
    },
  );

  const sections: [string, MessageKey][] = [
    ['status', 'status.heading'],
    ['rates', 'record.heading'],
    ['cards', 'cards.heading'],
    ['sessions', 'sessions.heading'],
    ['matches', 'matches.heading'],
    ['drafts', 'drafts.heading'],
    ['collection', 'collection.heading'],
    ['crafting', 'crafting.heading'],
    ['privacy', 'privacy.heading'],
  ];
</script>

<a class="skip" href="#content">{t('app.skip')}</a>
<header>
  <h1>{t('app.name')}</h1>
  <nav aria-label={t('app.sections')}>
    <ul>
      {#each sections as [id, heading] (id)}
        <li><a href="#{id}">{t(heading)}</a></li>
      {/each}
    </ul>
  </nav>
</header>
<main id="content" tabindex="-1">
  {#if failed}
    <p role="alert">{t('app.failed', {reason: failed})}</p>
  {/if}
  {#if view}
    <Status {view} />
    <Rates {view} />
    <Cards {view} />
    <Sessions {view} />
    <Matches {view} />
    <Drafts {view} />
    <Collection {view} />
    <Crafting {view} />
    <Privacy {view} />
  {:else if !failed}
    <p>{t('app.loading')}</p>
  {/if}
</main>
