<!-- A page's main column and a narrower one beside it, which follows the main one on a narrow screen. -->
<script lang="ts">
  import type {Snippet} from 'svelte';

  interface Props {
    /** The main column, or the part of it that comes before the side column on a narrow screen. */
    children: Snippet;
    /** The side column. */
    side: Snippet;
    /** The rest of the main column, which comes after the side column on a narrow screen. */
    more?: Snippet;
  }

  const {children, side, more}: Props = $props();
</script>

<div class="columns">
  <div class="main">{@render children()}</div>
  <div class="side">{@render side()}</div>
  {#if more}
    <div class="more">{@render more()}</div>
  {/if}
</div>

<style>
  .columns {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }

  /* A wide table scrolls inside its own panel rather than widening the column. */
  .columns > * {
    min-inline-size: 0;
  }

  /*
   * On a wide screen the side column takes the right and runs the page's
   * height; the main column's parts stack on the left, the last taking any
   * height the side column adds.
   */
  @media (width >= 64rem) {
    .columns {
      grid-template-areas:
        'main side'
        'more side';
      grid-template-columns: minmax(0, 1fr) 21rem;
      grid-template-rows: auto 1fr;
      column-gap: var(--space-3);
      align-items: start;
    }

    .main {
      grid-area: main;
    }

    .side {
      grid-area: side;
    }

    .more {
      grid-area: more;
    }
  }
</style>
