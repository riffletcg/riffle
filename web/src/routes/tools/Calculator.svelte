<!--
  A calculator's page: its form, its answer or the core's problems with what
  was asked, and its method in words. The server's answer is shown first;
  with scripts on, each change to the form is answered on this device by the
  core in its worker, and the address follows the form, so it can be kept or
  shared. Where the device cannot answer, the form is sent to the server as it
  is without scripts.
-->
<script lang="ts" generics="I, A extends {problems: Problem[]}">
  import {resolve} from '$app/paths';
  import {replaceState} from '$app/navigation';
  import {page} from '$app/state';
  import type {Snippet} from 'svelte';
  import type {Problem} from 'riffle-core';
  import Callout from '#lib/components/Callout.svelte';
  import Columns from '#lib/components/cards/Columns.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {coreWorker, workers} from '#lib/core.ts';
  import {latest} from '#lib/worker.ts';
  import {coreText, t} from '#lib/words.ts';
  import type {Ask, Calculator, Form} from './calculators.ts';

  interface Props {
    calculator: Calculator<I, A>;
    /** The server's form and its answer. */
    served: {form: Form; answer: A};
    title: string;
    description: string;
    /** The form's fields, bound to the form. */
    fields: Snippet<[Form]>;
    /** The answer in a line or a few figures, which a screen reader says as it changes. */
    headline: Snippet<[A]>;
    /** The answer in full: its chart and its table. */
    details: Snippet<[A]>;
    /** How the answer is worked out, in words, with the numbers asked. */
    method: Snippet<[A]>;
  }

  const {
    calculator,
    served,
    title,
    description,
    fields,
    headline,
    details,
    method,
  }: Props = $props();

  /** Asks the core in the page's one worker. */
  const askWorker: Ask = (name, ...args) => coreWorker()(name, args) as never;

  /** Writes a form's fields as an address's query. */
  const query = (fields: Form) =>
    new URLSearchParams(
      Object.entries(fields).map(([name, value]) => [
        name,
        String(value ?? ''),
      ]),
    ).toString();

  // The form and its answer start as the server's, and are the reader's from then on.
  // svelte-ignore state_referenced_locally
  const form = $state({...served.form});
  // svelte-ignore state_referenced_locally
  let answer = $state(served.answer);
  // Whether this device failed to answer, so the server answers from now on.
  let failed = $state(false);
  let asked = query(form);
  const problems = $derived(answer.problems);

  const work = latest((asking: string) =>
    calculator.work(askWorker, calculator.read(new URLSearchParams(asking))),
  );

  $effect(() => {
    const asking = query(form);
    if (asking === asked || !workers || failed) {
      return;
    }
    asked = asking;
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- the page's own address, already resolved
    replaceState(`${page.url.pathname}?${asking}`, {});
    work(asking).then(
      found => {
        answer = found ?? answer;
      },
      error => {
        console.error(error);
        failed = true;
      },
    );
  });

  /** Keeps the form on the page while this device answers it. */
  function submit(event: SubmitEvent) {
    if (workers && !failed) {
      event.preventDefault();
    }
  }
</script>

<Head title={t('layout.title', {page: title})} {description} />

<PageHeader eyebrow={t('tools.title')} {title} subtitle={description} />

<Columns>
  <Panel title={t('tools.ask')}>
    <form method="get" class="ask" onsubmit={submit}>
      {@render fields(form)}
      <button class="button" type="submit">{t('tools.work')}</button>
    </form>
    {#if failed}
      <Callout tone="warning" compact>{t('tools.failed')}</Callout>
    {/if}
  </Panel>

  <div role="status" class="headline">
    {#if problems.length}
      <Callout tone="bad">
        <p>{t('tools.problems')}</p>
        <ul>
          {#each problems as problem (`${problem.code} ${problem.path}`)}
            <li>{coreText(problem.code, problem.params)}</li>
          {/each}
        </ul>
      </Callout>
    {:else}
      {@render headline(answer)}
    {/if}
  </div>
  {#if !problems.length}
    {@render details(answer)}
  {/if}

  {#snippet side()}
    <Panel title={t('tools.method')}>
      {@render method(answer)}
    </Panel>
    <p class="small">
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with the game the tools were opened from -->
      <a href={resolve('/tools') + (form.game ? `?game=${form.game}` : '')}>
        {t('tools.all')}
      </a>
    </p>
  {/snippet}
</Columns>

<style>
  .ask {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr));
    gap: 0 var(--space-2);
    align-items: start;
  }

  .ask :global(.wide),
  .ask button {
    grid-column: 1 / -1;
  }

  .ask button {
    justify-self: start;
  }

  .headline {
    margin-block-end: var(--space-3);
  }
</style>
