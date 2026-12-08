<!-- Names a person, linked to their profile when the reader may see it. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import {person, type Names, type Place} from '#lib/people.ts';

  interface Props {
    id: string;
    /** The reader's account id, or nothing when they are signed out. */
    me?: string;
    names: Names;
    place?: Place;
  }

  const {id, me = '', names, place}: Props = $props();
  const named = $derived(names[id]);
</script>

{#if named}<a href={resolve('/people/[handle]', {handle: named.handle})}>
    <bdi>{person(id, me, names, place)}</bdi>
  </a>{:else}<bdi>{person(id, me, names, place)}</bdi>{/if}
