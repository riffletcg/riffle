<!--
  How the account's saved data is unlocked on a new device: approving a new
  device that asks, the passkeys that unlock it, and the passphrase. Each
  needs the master key, so this tab is unlocked first.
-->
<script lang="ts">
  import {enhance} from '$app/forms';
  import {refreshAll} from '$app/navigation';
  import {onMount} from 'svelte';
  import {passkeysWork} from '#lib/passkeys.ts';
  import type {Problem} from '#lib/problems.ts';
  import {
    approveDevice,
    deviceCode,
    isUnlocked,
    setPassphrase,
    unlocks,
    unlockWithPasskeyToo,
    type Account,
    type DeviceApproval,
  } from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';
  import Unlock from '../Unlock.svelte';
  import Refused from './Refused.svelte';
  import Section from './Section.svelte';

  interface Props {
    user: Account;
    passkeys: Array<{id: string; name: string}>;
    approvals: Array<DeviceApproval & {asked: Date}>;
    problem?: Problem;
  }

  const {user, passkeys, approvals, problem}: Props = $props();

  let open = $state(false);
  let prf = $state(false);
  let unlocking = $state<string[]>([]);
  const codes = $state<Record<string, string>>({});
  let refused = $state<Problem>();
  let done = $state<'approved' | 'passkey' | 'passphrase'>();
  let waiting = $state(false);
  let passphrase = $state('');
  let again = $state('');

  // The passphrase must be typed the same twice, as a field the browser checks.
  const mismatch = $derived(again !== '' && again !== passphrase);

  async function readUnlocks() {
    const read = await unlocks();
    if (!('problem' in read)) {
      unlocking = read.passkeys;
    }
  }

  onMount(() => {
    open = isUnlocked(user);
    prf = passkeysWork();
    if (open) {
      void readUnlocks();
    }
  });

  $effect(() => {
    for (const approval of approvals) {
      void deviceCode(approval.new_device_public_key).then(
        code => (codes[approval.request_id] = code),
      );
    }
  });

  /** Runs one change that needs the master key, then reads the page again. */
  async function run(
    changing: () => Promise<Problem | undefined>,
    finished: typeof done,
  ) {
    waiting = true;
    done = undefined;
    refused = await changing();
    waiting = false;
    if (!refused) {
      done = finished;
      await Promise.all([refreshAll(), readUnlocks()]);
    }
  }

  function savePassphrase(event: SubmitEvent) {
    event.preventDefault();
    void run(async () => {
      const problem = await setPassphrase(passphrase);
      if (!problem) {
        passphrase = again = '';
      }
      return problem;
    }, 'passphrase');
  }

  function unlocked() {
    open = true;
    void readUnlocks();
  }
</script>

<Section
  title={t('account.unlocking.heading')}
  id="unlocking"
  explain={t('account.unlocking.explain')}
>
  {#if problem ?? refused}
    <Refused problem={(problem ?? refused)!} passkeys={passkeys.length > 0} />
  {/if}
  <p class="status" role="status">
    {#if done}{t('account.unlocking.done', {done})}{/if}
  </p>
  {#if !user.has_keys}
    <p class="none">{t('account.unlocking.noKeys')}</p>
  {:else if !open}
    <div class="add">
      <Unlock account={user} onunlocked={unlocked} level={3} />
    </div>
  {:else}
    <h3 class="part">{t('account.devices.heading')}</h3>
    {#if approvals.length}
      <ul class="rows">
        {#each approvals as approval (approval.request_id)}
          <li>
            <p id="device-{approval.request_id}">
              {t('account.devices.asked', {asked: approval.asked})}
              <span class="detail">
                {t('account.devices.code')}
                <strong class="code">{codes[approval.request_id] ?? ''}</strong>
              </span>
            </p>
            <div class="actions">
              <button
                type="button"
                disabled={waiting}
                aria-describedby="device-{approval.request_id}"
                onclick={() => run(() => approveDevice(approval), 'approved')}
              >
                {t('account.devices.approve')}
              </button>
              <form method="post" action="?/refuseDevice" use:enhance>
                <input
                  type="hidden"
                  name="request"
                  value={approval.request_id}
                />
                <button
                  class="danger"
                  aria-describedby="device-{approval.request_id}"
                >
                  {t('account.devices.refuse')}
                </button>
              </form>
            </div>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="none">{t('account.devices.none')}</p>
    {/if}
    <!-- Reading the page again keeps this tab's keys, which loading it afresh would lose. -->
    <p class="none">
      <button type="button" class="quiet" onclick={() => refreshAll()}>
        {t('account.devices.check')}
      </button>
    </p>

    <h3 class="part">{t('account.unlocking.passkeys.heading')}</h3>
    {#if passkeys.length}
      <ul class="rows">
        {#each passkeys as passkey (passkey.id)}
          <li>
            <p>
              <strong>{passkey.name}</strong>
              {#if unlocking.includes(passkey.id)}
                <Badge tone="good">{t('account.unlocking.passkeys.on')}</Badge>
              {:else}
                <Badge>{t('account.unlocking.passkeys.off')}</Badge>
              {/if}
            </p>
          </li>
        {/each}
      </ul>
      <div class="add">
        <p>{t('account.unlocking.passkeys.explain')}</p>
        {#if prf}
          <button
            type="button"
            disabled={waiting}
            onclick={() =>
              run(
                () => unlockWithPasskeyToo(passkeys.map(passkey => passkey.id)),
                'passkey',
              )}
          >
            {t('account.unlocking.passkeys.button')}
          </button>
        {/if}
      </div>
    {:else}
      <p class="none">{t('account.unlocking.passkeys.none')}</p>
    {/if}

    <form class="add" onsubmit={savePassphrase}>
      <h3>{t('account.passphrase.heading')}</h3>
      <p>{t('account.passphrase.explain')}</p>
      <label for="passphrase">{t('account.passphrase.label')}</label>
      <input
        id="passphrase"
        type="password"
        autocomplete="new-password"
        minlength="15"
        maxlength="256"
        required
        bind:value={passphrase}
      />
      <label for="passphrase-again">{t('account.passphrase.again')}</label>
      <input
        id="passphrase-again"
        type="password"
        autocomplete="new-password"
        required
        aria-invalid={mismatch ? 'true' : undefined}
        aria-describedby={mismatch ? 'passphrase-mismatch' : undefined}
        bind:value={again}
      />
      {#if mismatch}
        <p id="passphrase-mismatch" class="small">
          {t('account.passphrase.mismatch')}
        </p>
      {/if}
      <button disabled={waiting || mismatch}>
        {t('account.passphrase.button')}
      </button>
    </form>
  {/if}
</Section>

<style>
  .status:empty {
    margin: 0;
  }

  .status,
  .part {
    margin: var(--space-1-5) var(--space-2) var(--space-0-5);
  }

  h3 {
    font-size: var(--size-text);
  }

  .code {
    font-family: var(--font-mono);
    letter-spacing: 0.1em;
  }

  .add > p {
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }
</style>
