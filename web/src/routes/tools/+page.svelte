<script lang="ts">
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import Head from '#lib/components/Head.svelte';
  import LinkTiles from '#lib/components/LinkTiles.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {games} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import {gameOf} from './calculators.ts';

  // Opened from a game's pages, the tools ask about that game's decks and
  // hands, and leave out what the game does not have, such as mulligans.
  const game = $derived(gameOf(page.url.searchParams));
  const asked = $derived(
    page.url.searchParams.has('game') ? `?game=${game}` : '',
  );
  const tiles = $derived(
    [
      {
        href: resolve('/tools/draw'),
        title: t('tools.draw.title'),
        text: t('tools.draw.description'),
      },
      {
        href: resolve('/tools/hand'),
        title: t('tools.hand.title'),
        text: t('tools.hand.description'),
      },
      ...(games[game].tools.mulligans
        ? [
            {
              href: resolve('/tools/mulligans'),
              title: t('tools.mulligans.title'),
              text: t('tools.mulligans.description'),
            },
          ]
        : []),
      {
        href: resolve('/tools/mana'),
        title: t('tools.mana.title'),
        text: t('tools.mana.description'),
      },
    ].map(tile => ({...tile, href: tile.href + asked, icon: 'chart' as const})),
  );
</script>

<Head
  title={t('layout.title', {page: t('tools.title')})}
  description={t('tools.description')}
/>

<PageHeader title={t('tools.title')} subtitle={t('tools.description')}>
  <p class="small">{t('tools.intro')}</p>
</PageHeader>

<Panel title={t('tools.pick')}>
  <LinkTiles {tiles} />
</Panel>

<Panel title={t('tools.explain')}>
  <h3>{t('tools.explain.draws')}</h3>
  <p>{t('tools.explain.drawsText')}</p>
  <h3>{t('tools.explain.atLeast')}</h3>
  <p>{t('tools.explain.atLeastText')}</p>
  <h3>{t('tools.explain.seen')}</h3>
  <p>{t('tools.seenMethod')}</p>
  <h3>{t('tools.explain.exact')}</h3>
  <p>{t('tools.explain.exactText')}</p>
</Panel>
