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

  // A browser that runs scripts goes on to the account by itself.
  $effect(() => {
    if (form?.step === 'done') {
      void goto(resolve('/account'), {replaceState: true});
    }
  });
</script>

<Head
  title={t('layout.title', {page: t('signIn.open.title')})}
  description={t('signIn.open.description')}
/>
<svelte:head><meta name="robots" content="noindex" /></svelte:head>

<SignInCard title={t('signIn.open.title')}>
  {#if refused}
    <Refusal problem={refused} />
    <p><Message id="signIn.open.again" /></p>
  {:else if form?.step === 'done'}
    <p><Message id="signIn.done" /></p>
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
