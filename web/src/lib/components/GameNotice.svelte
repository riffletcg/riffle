<script lang="ts">
  import {resolve} from '$app/paths';
  import {games, type Game} from '#lib/games.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    game: Game;
    /** The releases the page was built from, as `dataset/version`. */
    releases: string[];
  }

  const {game, releases}: Props = $props();
</script>

<footer class="small">
  <p>{t(games[game].notice)}</p>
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
    margin-block-start: var(--space-5);
  }
</style>
