<!-- The note a policy page carries while its words are a draft that waits on the owner and a lawyer. -->
<script lang="ts">
  import Callout from '#lib/components/Callout.svelte';
  import {t} from '#lib/words.ts';
</script>

<Callout tone="warning">
  <p>{t('document.draft')}</p>
</Callout>
