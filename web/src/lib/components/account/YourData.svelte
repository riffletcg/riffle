<!--
  The account's address and everything it holds: change the address, export
  everything as one file, or erase the account. Each needs a recent sign-in.
  A closed account may only export and erase.
-->
<script lang="ts">
  import {enhance} from '$app/forms';
  import {resolve} from '$app/paths';
  import {download} from '#lib/download.ts';
  import {failed, readProblem, type Problem} from '#lib/problems.ts';
  import {forgetDevice} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Callout from '../Callout.svelte';
  import Refused from './Refused.svelte';
  import Section from './Section.svelte';

  interface Props {
    email: string;
    /** The new address a link was sent to. */
    emailSent?: string;
    problem?: Problem;
    passkeys: boolean;
    /** Whether staff closed the account. */
    closed?: boolean;
  }

  const {email, emailSent, problem, passkeys, closed = false}: Props = $props();

  let exported = $state(false);
  let exportRefused = $state<Problem>();

  // A script downloads the export itself, so a refusal is shown here rather than on a page of its own.
  async function exportAll(event: SubmitEvent) {
    event.preventDefault();
    exported = false;
    exportRefused = undefined;
    try {
      const answer = await fetch(resolve('/account/export'), {
        method: 'POST',
        headers: {Accept: 'application/json, application/problem+json'},
      });
      if (!answer.ok) {
        exportRefused = await readProblem(answer);
        return;
      }
      const [, file] =
        /filename="([^"]+)"/.exec(
          answer.headers.get('content-disposition') ?? '',
        ) ?? [];
      download(await answer.text(), file, 'application/json');
      exported = true;
    } catch {
      exportRefused = failed;
    }
  }
</script>

<Section
  title={t('account.data.heading')}
  id="data"
  explain={t('account.data.explain')}
>
  {#if problem ?? exportRefused}
    <Refused problem={(exportRefused ?? problem)!} {passkeys} />
  {/if}
  <p class="status" role="status">
    {#if emailSent}
      {t('account.email.sent', {email: emailSent})}
    {:else if exported}
      {t('account.export.done')}
    {/if}
  </p>

  {#if !closed}
    <form class="add" method="post" action="?/changeEmail" use:enhance>
      <h3>{t('account.email.heading')}</h3>
      <p>{t('account.email.explain', {email})}</p>
      <label for="new-email">{t('account.email.label')}</label>
      <div class="field">
        <input
          id="new-email"
          name="email"
          type="email"
          autocomplete="email"
          required
        />
        <button>{t('account.email.button')}</button>
      </div>
    </form>
  {/if}

  <form
    class="add"
    method="post"
    action={resolve('/account/export')}
    onsubmit={exportAll}
  >
    <h3>{t('account.export.heading')}</h3>
    <p>{t('account.export.explain')}</p>
    <button>{t('account.export.button')}</button>
  </form>

  <!-- Once the account is erased, this browser's copy of its rows goes too. -->
  <form
    class="add"
    method="post"
    action="?/erase"
    use:enhance={() =>
      async ({result, update}) => {
        if (result.type === 'success') {
          await forgetDevice();
        }
        await update();
      }}
  >
    <h3>{t('account.erase.heading')}</h3>
    <Callout tone="bad" icon="warning">
      <p>{t('account.erase.warning')}</p>
      <p>{t('account.erase.explain')}</p>
    </Callout>
    <label for="erase-email">{t('account.erase.label', {email})}</label>
    <div class="field">
      <input
        id="erase-email"
        name="email"
        type="email"
        autocomplete="off"
        required
      />
      <button class="danger">{t('account.erase.button')}</button>
    </div>
  </form>
</Section>

<style>
  .status:empty {
    margin: 0;
  }

  .status {
    margin: var(--space-1-5) var(--space-2) 0;
  }

  h3 {
    margin-block: 0 var(--space-0-5);
    font-size: var(--size-text);
  }

  form + form {
    border-radius: 0;
  }

  form:last-child {
    border-radius: 0 0 var(--radius) var(--radius);
  }

  .add > p {
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }
</style>
