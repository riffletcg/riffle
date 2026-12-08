<script lang="ts">
  import ListPage from '#lib/components/social/ListPage.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();
</script>

<ListPage {data} gone="social.link.gone" />
