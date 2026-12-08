<script lang="ts">
  import {resolve} from '$app/paths';
  import {games, type Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';
  import {siteNotice} from './SiteFooter.svelte';

  interface Props {
    game: Game;
    /** The releases the page was built from, as `dataset/version`. */
    releases: string[];
  }

  const {game, releases}: Props = $props();
</script>

<footer class="small">
  {#if games[game].notice !== siteNotice}
    <p>{t(games[game].notice)}</p>
  {/if}
  <p>{t('release.pictures')}</p>
  {#each releases as release (release)}
    {@const [dataset, version] = release.split('/')}
    <p>
      {t('release.from', {dataset, version})}
      <a
        href={resolve('/data/[dataset]/[version]/[...file]', {
          dataset,
          version,
          file: 'manifest.json',
        })}
      >
        {t('release.manifest')}
      </a>
    </p>
  {/each}
</footer>

<style>
  footer {
    margin-block-start: var(--space-6);
    padding-block-start: var(--space-2);
    border-block-start: 0.0625rem solid var(--color-line);
    font-size: var(--size-xs);
  }

  p {
    max-inline-size: 52rem;
    margin-block-end: var(--space-0-5);
  }
</style>
