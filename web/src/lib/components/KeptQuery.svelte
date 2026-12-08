<!-- The fields of this page's address that a form asking for the page again does not set itself, kept as they are. -->
<script lang="ts">
  import {page} from '$app/state';

  interface Props {
    /** The fields the form sets itself. */
    sets: string[];
  }

  const {sets}: Props = $props();

  const kept = $derived(
    [...page.url.searchParams].filter(([name]) => !sets.includes(name)),
  );
</script>

{#each kept as [name, value] (name)}
  <input type="hidden" {name} {value} />
{/each}
