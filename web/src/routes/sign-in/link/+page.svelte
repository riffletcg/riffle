<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolve} from '$app/paths';
  import Head from '#lib/components/Head.svelte';
  import Message from '#lib/components/Message.svelte';
  import Refusal from '#lib/components/Refusal.svelte';
  import SignInCard from '#lib/components/account/SignInCard.svelte';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data, form}: PageProps = $props();

  // A link that carries no token was never sent.
  const unsent = {code: 'accounts.link_invalid', params: {}};
  const refused = $derived(
    form?.step === 'refused' ? form.problem : data.held ? undefined : unsent,
  );

  // Where a finished sign-in goes: the page it began from, or the account.
  const next = $derived(
    form?.step === 'done' ? (form.back ?? resolve('/account')) : undefined,
  );

  // A browser that runs scripts goes on by itself.
  $effect(() => {
    if (next) {
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of the site's own, which the server checked
      void goto(next, {replaceState: true});
    }
  });
</script>

<Head
  title={t('layout.title', {page: t('signIn.open.title')})}
  description={t('signIn.open.description')}
  indexed={false}
/>

<SignInCard title={t('signIn.open.title')}>
  {#if refused}
    <Refusal problem={refused} />
    <p><Message id="signIn.open.again" /></p>
  {:else if form?.step === 'done' && form.back}
    <p>
      {t('signIn.doneElsewhere')}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- a path of the site's own, which the server checked -->
      <a href={form.back}>{t('signIn.goBack')}</a>
    </p>
  {:else if form?.step === 'done'}
    <p><Message id="signIn.done" /></p>
  {:else if form?.step === 'changed'}
    <p><Message id="signIn.changed" /></p>
  {:else if form?.step === 'age'}
    <p>{t('signIn.age.explain')}</p>
    {#if form.problem}
      <Refusal id="age-problem" problem={form.problem} />
    {/if}
    <form method="post">
      <label for="age">{t('signIn.age.label')}</label>
      <input
        id="age"
        name="age"
        type="number"
        inputmode="numeric"
        min="0"
        max={data.oldest}
        step="1"
        autocomplete="off"
        required
        aria-invalid={form.problem ? 'true' : undefined}
        aria-describedby={form.problem ? 'age-problem' : undefined}
      />
      <button>{t('signIn.age.button')}</button>
    </form>
  {:else}
    <p>{t('signIn.open.explain')}</p>
    <form method="post">
      <button>{t('signIn.open.button')}</button>
    </form>
  {/if}
</SignInCard>
