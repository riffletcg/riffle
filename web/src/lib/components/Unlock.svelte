<!-- Unlocks the account's saved data in this tab: makes the keys the first time, then opens them with a passkey, the recovery words, the passphrase, or another device's approval. -->
<script lang="ts">
  import {onMount} from 'svelte';
  import {passkeysWork} from '#lib/passkeys.ts';
  import type {Problem} from '#lib/problems.ts';
  import {
    askAnotherDevice,
    heedWaiting,
    makeKeys,
    unlock,
    unlockByPasskey,
    unlocks,
    type Account,
    type Unlocks,
  } from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Callout from './Callout.svelte';
  import Refusal from './Refusal.svelte';

  interface Props {
    account: Account;
    /** Called once this tab holds the keys. */
    onunlocked: () => void;
    /** The level of the step's heading: 2 on a page of its own, 3 inside a part of one. */
    level?: 2 | 3;
  }

  const {account, onunlocked, level = 2}: Props = $props();
  const heading = $derived(`h${level}`);

  let how = $state<'recovery' | 'passphrase'>('recovery');
  let secret = $state('');
  let words = $state<string>();
  let kept = $state(false);
  let waiting = $state(false);
  let refused = $state<Problem>();
  // Another tab of this browser has the saved data open, and this one waits for it to close.
  let otherTab = $state(false);
  // The ways besides the recovery words, once a script has read them.
  let ways = $state<Unlocks>({passkeys: [], passphrase: false});
  let passkeys = $state(false);
  // The code of a request another device is asked to approve, while it waits.
  let asking = $state<{code: string; stop: AbortController}>();

  onMount(() => {
    heedWaiting(waiting => (otherTab = waiting));
    if (account.has_keys) {
      void unlocks().then(read => {
        if (!('problem' in read)) {
          ways = read;
          passkeys = read.passkeys.length > 0 && passkeysWork();
        }
      });
    }
    return () => asking?.stop.abort();
  });

  /** Runs one way of unlocking, and goes on when it opened the keys. */
  async function attempt(opening: () => Promise<Problem | undefined>) {
    waiting = true;
    refused = await opening();
    waiting = false;
    if (!refused) {
      secret = '';
      onunlocked();
    }
  }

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

  function open(event: SubmitEvent) {
    event.preventDefault();
    void attempt(() => unlock(account, how, secret.trim()));
  }

  async function askDevice() {
    refused = undefined;
    const asked = await askAnotherDevice(account);
    if ('problem' in asked) {
      refused = asked.problem;
      return;
    }
    const stop = new AbortController();
    asking = {code: asked.code, stop};
    await attempt(() => asked.answer(stop.signal)).catch(() => {});
    asking = undefined;
  }
</script>

{#if refused}
  <Refusal problem={refused} />
{/if}
{#if otherTab}
  <p role="status">{t('unlock.otherTab')}</p>
{/if}

{#if words}
  <svelte:element this={heading}>{t('unlock.words.heading')}</svelte:element>
  <p>{t('unlock.words.explain')}</p>
  <p class="words">{words}</p>
  <Callout tone="warning">
    <p>{t('unlock.words.warning')}</p>
  </Callout>
  <label>
    <input type="checkbox" bind:checked={kept} />
    {t('unlock.words.kept')}
  </label>
  <button type="button" disabled={!kept} onclick={onunlocked}>
    {t('unlock.words.done')}
  </button>
{:else if !account.has_keys}
  <svelte:element this={heading}>{t('unlock.make.heading')}</svelte:element>
  <p>{t('unlock.make.explain')}</p>
  <button type="button" disabled={waiting} onclick={make}>
    {t('unlock.make.button')}
  </button>
{:else if asking}
  <svelte:element this={heading}>{t('unlock.device.heading')}</svelte:element>
  <p>{t('unlock.device.waiting')}</p>
  <p>
    {t('unlock.device.code')}
    <strong class="code">{asking.code}</strong>
  </p>
  <button type="button" class="quiet" onclick={() => asking?.stop.abort()}>
    {t('unlock.device.stop')}
  </button>
{:else}
  <svelte:element this={heading} id="unlock">
    {t('unlock.heading')}
  </svelte:element>
  <p>{t('unlock.explain')}</p>
  {#if passkeys}
    <button
      type="button"
      disabled={waiting}
      onclick={() => attempt(() => unlockByPasskey(account))}
    >
      {t('unlock.passkey')}
    </button>
  {/if}
  <form aria-labelledby="unlock" onsubmit={open}>
    {#if ways.passphrase}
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
    {/if}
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
  <p class="small">{t('unlock.device.explain')}</p>
  <button type="button" class="quiet" disabled={waiting} onclick={askDevice}>
    {t('unlock.device.button')}
  </button>
{/if}

<style>
  .words {
    padding: var(--space-2);
    border: 0.0625rem solid var(--color-line-strong);
    border-radius: var(--radius);
    background: var(--color-surface);
    font-family: var(--font-mono);
  }

  .code {
    font-family: var(--font-mono);
    font-size: var(--size-lead);
    letter-spacing: 0.1em;
  }
</style>
