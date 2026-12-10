<!-- A source's name, linked to the address its release's manifest gives for it, where it gives one. -->
<script lang="ts">
  interface Props {
    source: string;
    url?: string;
  }

  const {source, url}: Props = $props();
</script>

{#if url}
  <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- an outside address, as a release's manifest names it -->
  <a href={url}>{source}</a>
{:else}
  {source}
{/if}
