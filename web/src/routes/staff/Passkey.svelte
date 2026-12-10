<!-- What a staff page shows a staff account that was not signed in with a passkey, which every staff route needs. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import {t} from '#lib/words.ts';
</script>

<EmptyState title={t('staff.passkey')} icon="account" level={2}>
  <p>{t('staff.passkeyExplain')}</p>
  {#snippet actions()}
    <a class="button" href={resolve('/sign-in')}>{t('signIn.title')}</a>
  {/snippet}
</EmptyState>
