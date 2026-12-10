<!-- One field of a calculator's form: its label, a whole number, text, or a choice, and a note on what to write. -->
<script lang="ts">
  interface Props {
    /** The name the field has in the page's address, which is also its id. */
    name: string;
    label: string;
    value: string | number | undefined;
    /** A sentence on what to write, read with the field. */
    note?: string;
    /** Text, such as a cost or a source's letters, in place of a whole number. */
    text?: boolean;
    /** The choices, each value with its words, in place of a whole number. */
    options?: Array<{value: string; label: string}>;
    min?: number;
    max?: number;
  }

  // A component's props are read in one destructuring, which binding makes `let`.
  /* eslint-disable prefer-const */
  let {
    name,
    label,
    value = $bindable(),
    note,
    text,
    options,
    min = 0,
    max,
  }: Props = $props();
  /* eslint-enable prefer-const */
  const described = $derived(note ? `${name}-note` : undefined);
</script>

<div class="field">
  <label for={name}>{label}</label>
  {#if options}
    <select id={name} {name} aria-describedby={described} bind:value>
      {#each options as option (option.value)}
        <option value={option.value}>{option.label}</option>
      {/each}
    </select>
  {:else if text}
    <input
      id={name}
      {name}
      autocomplete="off"
      spellcheck="false"
      aria-describedby={described}
      bind:value
    />
  {:else}
    <input
      id={name}
      {name}
      type="number"
      inputmode="numeric"
      {min}
      {max}
      step="1"
      aria-describedby={described}
      bind:value
    />
  {/if}
  {#if note}
    <p id={described} class="small">{note}</p>
  {/if}
</div>

<style>
  .field :is(input, select) {
    inline-size: 100%;
    max-inline-size: none;
  }

  .field p {
    margin-block: var(--space-0-5) 0;
    color: var(--color-text-muted);
  }
</style>
