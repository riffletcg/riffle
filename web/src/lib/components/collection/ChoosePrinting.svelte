<!-- A choice among the printings a line or row fits, when its words fit more than one: a list of them, the first chosen until another is, and a button that takes the one chosen. -->
<script lang="ts" generics="F extends Fit">
  import type {Fit} from '#lib/collection.ts';
  import {printingName} from './printing.ts';

  interface Props {
    /** The list's id, one on the page. */
    id: string;
    label: string;
    /** What the button that takes the printing chosen says. */
    button: string;
    fits: F[];
    onchoose: (fit: F) => void;
  }

  const {id, label, button, fits, onchoose}: Props = $props();

  let picked = $state<string>();
  const chosen = $derived(
    fits.find(fit => fit.product_id === picked) ?? fits[0],
  );

  function choose(event: SubmitEvent) {
    event.preventDefault();
    onchoose(chosen);
  }
</script>

<form onsubmit={choose}>
  <label for={id}>{label}</label>
  <select {id} bind:value={() => chosen.product_id, value => (picked = value)}>
    {#each fits as fit (fit.product_id)}
      <option value={fit.product_id}>{printingName(fit.printing)}</option>
    {/each}
  </select>
  <button>{button}</button>
</form>

<style>
  form {
    margin-block: var(--space-1) var(--space-2);
  }
</style>
