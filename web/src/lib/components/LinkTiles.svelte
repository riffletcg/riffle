<!-- Links laid out as tiles, each with its drawing, its name, and a sentence about where it leads, such as the areas of the site. -->
<script lang="ts" module>
  import type {IconName} from './Icon.svelte';

  export interface Tile {
    href: string;
    icon: IconName;
    title: string;
    /** A sentence on what the page holds. */
    text?: string;
  }
</script>

<script lang="ts">
  import Icon from './Icon.svelte';

  interface Props {
    tiles: Tile[];
  }

  const {tiles}: Props = $props();
</script>

<ul class="tiles">
  {#each tiles as tile (tile.href)}
    <li>
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- each address is resolved where the tiles are made -->
      <a href={tile.href}>
        <span class="mark"><Icon name={tile.icon} /></span>
        <span class="words">
          <strong>{tile.title}</strong>
          {#if tile.text}
            <span>{tile.text}</span>
          {/if}
        </span>
      </a>
    </li>
  {/each}
</ul>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
    gap: var(--space-1);
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    margin: 0;
  }

  a {
    display: flex;
    align-items: center;
    gap: var(--space-1-5);
    block-size: 100%;
    min-block-size: var(--target);
    padding: var(--space-1-5);
    border-radius: var(--radius);
    color: var(--color-text);
    text-decoration: none;
  }

  a:hover {
    background: var(--color-tint);
  }

  /* A tile with a sentence lines its drawing up with the name, not the middle. */
  a:has(.words > span) {
    align-items: start;
  }

  .mark {
    display: grid;
    flex: none;
    place-items: center;
    inline-size: 2.5rem;
    block-size: 2.5rem;
    border-radius: var(--radius);
    background: var(--color-tint);
    color: var(--color-link);
  }

  a:hover .mark {
    background: var(--color-surface);
  }

  .words {
    display: flex;
    flex-direction: column;
    gap: var(--space-0-5);
  }

  a:hover strong {
    color: var(--color-link-hover);
  }

  .words span {
    color: var(--color-text-muted);
    font-size: var(--size-small);
    line-height: var(--leading-dense);
  }
</style>
