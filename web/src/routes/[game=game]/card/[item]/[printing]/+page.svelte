<script lang="ts">
  import Card from '../Card.svelte';
  import type {PageProps} from './$types';

  const {data, params}: PageProps = $props();
</script>

<Card {data} game={params.game} own />
