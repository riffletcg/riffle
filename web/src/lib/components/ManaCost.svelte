<!-- A cost or a line of rules text, such as "{2}{W}{U}", with each symbol drawn as Riffle's own small badge and read out in words. -->
<script lang="ts" module>
  import type {MessageKey} from '#lib/i18n.ts';

  // The symbols with a word of their own; a number is generic mana, and any
  // other symbol is read as it is written.
  const words: Record<string, MessageKey> = {
    W: 'mana.W',
    U: 'mana.U',
    B: 'mana.B',
    R: 'mana.R',
    G: 'mana.G',
    C: 'mana.C',
    S: 'mana.S',
    T: 'mana.T',
    Q: 'mana.Q',
    E: 'mana.E',
  };
  const colours = new Set(['W', 'U', 'B', 'R', 'G']);
</script>

<script lang="ts">
  import {t} from '#lib/words.ts';

  interface Props {
    /** The text, with each symbol in braces as the card data writes it. */
    cost: string;
  }

  const {cost}: Props = $props();

  interface Symbol {
    shown: string;
    said: string;
    classes: string;
  }

  /** One part of a symbol in words: a number of generic mana, a named symbol, or itself. */
  function said(part: string): string {
    if (/^\d+$/.test(part)) {
      return t('mana.generic', {count: Number(part)});
    }
    return words[part] ? t(words[part]) : part;
  }

  /** Reads one symbol, such as `W`, `2`, `W/U` (hybrid), or `R/P` (Phyrexian). */
  function read(inside: string): Symbol {
    const [first, second] = inside.split('/');
    const tint = (part: string) =>
      colours.has(part) ? part.toLowerCase() : 'c';
    if (second === 'P') {
      return {
        shown: inside,
        said: t('mana.phyrexian', {colour: said(first)}),
        classes: tint(first),
      };
    }
    if (second !== undefined) {
      return {
        shown: inside,
        said: t('mana.hybrid', {first: said(first), second: said(second)}),
        classes: `hybrid first-${tint(first)} second-${tint(second)}`,
      };
    }
    return {shown: inside, said: said(inside), classes: tint(inside)};
  }

  // The text between symbols stays as it is, such as the " // " between the
  // halves of a split card, or the words of a rule.
  const parts = $derived(
    cost
      .split(/(\{[^}]+\})/)
      .filter(Boolean)
      .map(part =>
        part.startsWith('{') && part.endsWith('}')
          ? read(part.slice(1, -1))
          : part,
      ),
  );
</script>

<span class="cost">
  {#each parts as part, at (at)}{#if typeof part === 'string'}{part}{:else}<span
        class="symbol {part.classes}"
        aria-hidden="true"
      >
        {part.shown}
      </span><span class="visually-hidden">{` ${part.said} `}</span>{/if}{/each}
</span>

<style>
  .symbol {
    --tint: var(--mana-c);
    --ink: var(--mana-c-ink);

    display: inline-grid;
    place-items: center;
    min-inline-size: 1.375em;
    block-size: 1.375em;
    margin-inline: 0.0625em;
    padding-inline: 0.3em;
    border-radius: var(--radius-pill);
    background: var(--tint);
    box-shadow: inset 0 0 0 0.0625rem rgb(27 22 32 / 0.12);
    color: var(--ink);
    font: 700 0.75em / 1 var(--font-text);
    font-variant-numeric: tabular-nums;
    vertical-align: 0.1em;
    white-space: nowrap;
  }

  .w {
    --tint: var(--mana-w);
    --ink: var(--mana-w-ink);
  }

  .u {
    --tint: var(--mana-u);
    --ink: var(--mana-u-ink);
  }

  .b {
    --tint: var(--mana-b);
    --ink: var(--mana-b-ink);
  }

  .r {
    --tint: var(--mana-r);
    --ink: var(--mana-r-ink);
  }

  .g {
    --tint: var(--mana-g);
    --ink: var(--mana-g-ink);
  }

  /* A hybrid symbol is split corner to corner between its two colours, with dark ink on both. */
  .hybrid {
    --ink: var(--color-text);

    background: linear-gradient(135deg, var(--first) 50%, var(--second) 50%);
  }

  .first-w {
    --first: var(--mana-w);
  }
  .first-u {
    --first: var(--mana-u);
  }
  .first-b {
    --first: var(--mana-b-soft);
  }
  .first-r {
    --first: var(--mana-r);
  }
  .first-g {
    --first: var(--mana-g);
  }
  .first-c {
    --first: var(--mana-c);
  }
  .second-w {
    --second: var(--mana-w);
  }
  .second-u {
    --second: var(--mana-u);
  }
  .second-b {
    --second: var(--mana-b-soft);
  }
  .second-r {
    --second: var(--mana-r);
  }
  .second-g {
    --second: var(--mana-g);
  }
  .second-c {
    --second: var(--mana-c);
  }
</style>
