<script lang="ts">
  import {onMount} from 'svelte';
  import type {Problem} from '#lib/problems.ts';
  import {heedWaiting, makeKeys, unlock, type Account} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Refusal from './Refusal.svelte';

  interface Props {
    account: Account;
    /** Called once this tab holds the keys. */
    onunlocked: () => void;
  }

  const {account, onunlocked}: Props = $props();

  let how = $state<'recovery' | 'passphrase'>('recovery');
  let secret = $state('');
  let words = $state<string>();
  let kept = $state(false);
  let waiting = $state(false);
  let refused = $state<Problem>();
  // Another tab of this browser has the saved data open, and this one waits for it to close.
  let otherTab = $state(false);

  onMount(() => heedWaiting(waiting => (otherTab = waiting)));

  async function make() {
    waiting = true;
    const made = await makeKeys(account);
    waiting = false;
    if ('problem' in made) {
      refused = made.problem;
    } else {
      words = made.words;
    }
  }

  async function open(event: SubmitEvent) {
    event.preventDefault();
    waiting = true;
    refused = await unlock(account, how, secret.trim());
    waiting = false;
    if (!refused) {
      secret = '';
      onunlocked();
    }
  }
</script>

{#if refused}
  <Refusal problem={refused} />
{/if}
{#if otherTab}
  <p role="status">{t('unlock.otherTab')}</p>
{/if}

{#if words}
  <h2>{t('unlock.words.heading')}</h2>
  <p>{t('unlock.words.explain')}</p>
  <p class="words">{words}</p>
  <label>
    <input type="checkbox" bind:checked={kept} />
    {t('unlock.words.kept')}
  </label>
  <button type="button" disabled={!kept} onclick={onunlocked}>
    {t('unlock.words.done')}
  </button>
{:else if !account.has_keys}
  <h2>{t('unlock.make.heading')}</h2>
  <p>{t('unlock.make.explain')}</p>
  <button type="button" disabled={waiting} onclick={make}>
    {t('unlock.make.button')}
  </button>
{:else}
  <h2 id="unlock">{t('unlock.heading')}</h2>
  <p>{t('unlock.explain')}</p>
  <form aria-labelledby="unlock" onsubmit={open}>
    <fieldset>
      <legend>{t('unlock.how')}</legend>
      <label>
        <input type="radio" value="recovery" bind:group={how} />
        {t('unlock.recovery')}
      </label>
      <label>
        <input type="radio" value="passphrase" bind:group={how} />
        {t('unlock.passphrase')}
      </label>
    </fieldset>
    <label for="secret">
      {how === 'recovery' ? t('unlock.recovery') : t('unlock.passphrase')}
    </label>
    <input
      id="secret"
      type="password"
      autocomplete="off"
      required
      bind:value={secret}
    />
    <button disabled={waiting}>{t('unlock.button')}</button>
  </form>
{/if}

<style>
  .words {
    padding: var(--space-1);
    border: 0.0625rem solid var(--color-text);
    font-family: ui-monospace, monospace;
  }

  fieldset {
    margin: 0 0 var(--space-2);
    border: 0;
    padding: 0;
  }

  legend {
    font-weight: bold;
  }
</style>
