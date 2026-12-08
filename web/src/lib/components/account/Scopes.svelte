<!-- What a token or an app may reach, area by area: reading, or reading and changing. -->
<script lang="ts">
  import {reachOf} from '#lib/sharing.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    scopes: string[];
  }

  const {scopes}: Props = $props();
</script>

<span class="scopes">
  {#each reachOf(scopes) as { area, reach } (area)}
    <span>
      {t('account.scope', {area: t('account.area', {area}), reach})}
    </span>
  {/each}
</span>

<style>
  .scopes > span:not(:last-child)::after {
    content: ' · ';
  }
</style>
