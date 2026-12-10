<script lang="ts">
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Icon from '#lib/components/Icon.svelte';
  import LinkTiles from '#lib/components/LinkTiles.svelte';
  import Message from '#lib/components/Message.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {games, type Game} from '#lib/games.ts';
  import type {MessageKey} from '#lib/i18n.ts';
  import {areas, gamePages} from '#lib/navigation.ts';
  import {resolveStatic} from '#lib/paths.ts';
  import {t} from '#lib/words.ts';

  const shown = Object.keys(games) as Game[];
  const rules: MessageKey[] = [
    'home.rules.free',
    'home.rules.reading',
    'home.rules.tracking',
    'home.rules.open',
  ];
</script>

<Head title={t('site.name')} description={t('site.tagline')} />

<section class="opening">
  <h1>{t('site.tagline')}</h1>
  <p>{t('home.what')}</p>
</section>

<section aria-labelledby="games">
  <h2 id="games">{t('home.games')}</h2>
  <div class="games">
    {#each shown as game (game)}
      <Panel title={t(games[game].name)} level={3}>
        <LinkTiles
          tiles={gamePages.map(each => ({
            href: resolve(each.route, {game}),
            icon: each.icon,
            title: t(each.label),
          }))}
        />
      </Panel>
    {/each}
  </div>
</section>

<section aria-labelledby="tools">
  <h2 id="tools">{t('home.tools')}</h2>
  <Panel>
    <LinkTiles
      tiles={areas.map(area => ({
        href: resolveStatic(area.path),
        icon: area.icon,
        title: t(area.label),
        text: t(area.description),
      }))}
    />
  </Panel>
</section>

<section class="rules" aria-labelledby="rules">
  <h2 id="rules">{t('home.rules.heading')}</h2>
  <ul>
    {#each rules as rule (rule)}
      <li><Icon name="check" />{t(rule)}</li>
    {/each}
  </ul>
  <p><Message id="home.rules.more" /></p>
</section>

<p class="state"><Message id="home.state" /></p>

<style>
  .opening {
    margin-block: var(--space-4) var(--space-7);
    text-align: center;
  }

  .opening h1 {
    max-inline-size: 52rem;
    margin-inline: auto;
    font-size: var(--size-display);
    letter-spacing: -0.03em;
  }

  .opening p {
    max-inline-size: 40rem;
    margin-inline: auto;
    color: var(--color-text-muted);
    font-size: var(--size-lead);
  }

  h2 {
    margin-block: 0 var(--space-2);
    color: var(--color-text-muted);
    font-size: var(--size-xs);
    font-weight: 650;
    letter-spacing: var(--tracking-caps);
    text-transform: uppercase;
  }

  section + section {
    margin-block-start: var(--space-6);
  }

  /* The games sit side by side where there is room. */
  .games {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr));
    gap: 0 var(--space-2);
  }

  .rules {
    padding: var(--space-4);
    border-radius: var(--radius-large);
    background: var(--color-deep);
    color: var(--color-on-brand);
  }

  .rules h2 {
    color: var(--color-tint-strong);
  }

  .rules ul {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
    gap: var(--space-1-5) var(--space-3);
    max-inline-size: none;
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
  }

  .rules li {
    display: flex;
    margin: 0;
    gap: var(--space-1);
    font-size: var(--size-lead);
    font-weight: 550;
    line-height: var(--leading-heading);
  }

  .rules li :global(.icon) {
    flex: none;
    color: var(--color-orange);
  }

  .rules p {
    margin: 0;
  }

  .rules p :global(a) {
    color: var(--color-on-brand);
    font-weight: 600;
  }

  .rules :global(a:focus-visible) {
    outline-color: var(--color-on-brand);
  }

  .state {
    margin: var(--space-4) auto 0;
    color: var(--color-text-muted);
    font-size: var(--size-small);
    text-align: center;
  }
</style>
