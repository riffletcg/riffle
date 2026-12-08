<!-- A set's short code, such as M3C, drawn as a small chip so a column of them reads at a glance. -->
<script lang="ts">
  interface Props {
    code: string;
  }

  const {code}: Props = $props();
</script>

<span class="set-code">{code}</span>

<style>
  .set-code {
    display: inline-block;
    min-inline-size: 3.25em;
    padding: 0.0625rem 0.375rem;
    border: 0.0625rem solid var(--color-line-strong);
    border-radius: var(--radius-small);
    background: var(--color-shade);
    color: var(--color-text);
    font: 600 var(--size-xs) / 1.5 var(--font-mono);
    letter-spacing: 0.02em;
    text-align: center;
    text-transform: uppercase;
    white-space: nowrap;
  }
</style>
