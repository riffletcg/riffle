<!--
  Why a change to the account was refused. When the change needs a recent
  sign-in, an account with a passkey can sign in again here with it, and
  then make the change again.
-->
<script lang="ts">
  import {refreshAll} from '$app/navigation';
  import {onMount} from 'svelte';
  import {passkeysWork, signInWithPasskey} from '#lib/passkeys.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import Refusal from '../Refusal.svelte';

  interface Props {
    problem: Problem;
    /** Whether the account has a passkey to sign in again with. */
    passkeys: boolean;
  }

  const {problem, passkeys}: Props = $props();

  let usable = $state(false);
  let confirmed = $state(false);
  let failed = $state<Problem>();

  onMount(() => {
    usable = passkeys && passkeysWork();
  });

  // The passkey may be another account's, so the page is read again for whoever is signed in now.
  async function confirm() {
    failed = await signInWithPasskey();
    confirmed = !failed;
    if (confirmed) {
      await refreshAll();
    }
  }
</script>

{#if confirmed}
  <p class="callout-line" role="status">{t('account.confirmed')}</p>
{:else}
  <Refusal problem={failed ?? problem} />
  {#if usable && problem.code === 'request.reauthentication_required'}
    <p class="callout-line">
      <button type="button" class="quiet" onclick={confirm}>
        {t('account.confirm')}
      </button>
    </p>
  {/if}
{/if}

<style>
  .callout-line {
    max-inline-size: none;
    margin: var(--space-1-5) var(--space-2);
  }
</style>
