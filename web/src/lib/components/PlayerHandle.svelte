<!-- A player's handle at a source, linked to their Riffle profile when a verified claim ties the two. -->
<script lang="ts">
  import {resolve} from '$app/paths';

  interface Props {
    handle: string;
    /** The handle of the Riffle profile the source's handle links to, if any. */
    profile?: string | null;
  }

  const {handle, profile}: Props = $props();
</script>

{#if profile}
  <a href={resolve('/people/[handle]', {handle: profile})}>
    <bdi>{handle}</bdi>
  </a>
{:else}
  <bdi>{handle}</bdi>
{/if}
