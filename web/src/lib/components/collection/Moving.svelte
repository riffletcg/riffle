<!-- A change of the printing a lot's copies are: they move to the lot of the right printing, as a correction that states no money. -->
<script lang="ts">
  import {untrack} from 'svelte';
  import type {Fit, Lot} from '#lib/collection.ts';
  import {t} from '#lib/words.ts';
  import Panel from '../Panel.svelte';
  import {printingName} from './printing.ts';

  interface Props {
    /** The lots copies can be moved from, in the order they are offered. */
    lots: Lot[];
    /** Each lot's name as a reader knows it, by the lot's id. */
    names: ReadonlyMap<string, string>;
    /** The card each lot holds, by the lot's id, once it is matched. */
    items: ReadonlyMap<string, string>;
    /** Every other printing of a lot's card, each as the lot would hold it. */
    onprintings: (lot: Lot, item: string) => Promise<Fit[]>;
    /** Moves copies from a lot to the lot of a printing, and says whether it was saved. */
    onmove: (lot: Lot, copies: number, fit: Fit) => Promise<boolean>;
  }

  const {lots, names, items, onprintings, onmove}: Props = $props();

  let chosen = $state<string>();
  let picked = $state<string>();
  let copies = $state(1);
  // The chosen lot's other printings, by the lot's id, once they are read.
  let printings = $state<{lot: string; fits: Fit[]}>();

  const lot = $derived(lots.find(each => each.id === chosen) ?? lots[0]);
  const held = $derived(lot?.quantity ?? 0);
  const fits = $derived(
    printings && printings.lot === lot?.id ? printings.fits : undefined,
  );
  const fit = $derived(
    fits?.find(each => each.product_id === picked) ?? fits?.[0],
  );

  // A lot's other printings are read once it is chosen and its card is
  // matched; only the latest lot's are kept.
  $effect(() => {
    const id = lot?.id;
    const item = id && items.get(id);
    untrack(() => {
      const from = lots.find(each => each.id === id);
      if (from && item) {
        void onprintings(from, item).then(fits => {
          if (lot?.id === id) {
            printings = {lot: id!, fits};
          }
        });
      }
    });
  });

  async function move(event: SubmitEvent) {
    event.preventDefault();
    if (lot && fit && (await onmove(lot, copies, fit))) {
      copies = 1;
    }
  }
</script>

<Panel title={t('collection.move.heading')} id="move">
  <p id="move-help" class="small">{t('collection.move.help')}</p>
  <form aria-labelledby="move" aria-describedby="move-help" onsubmit={move}>
    <label for="move-lot">{t('collection.record.lot')}</label>
    <select
      id="move-lot"
      bind:value={() => lot?.id, value => (chosen = value)}
      required
    >
      {#each lots as each (each.id)}
        <option value={each.id}>{names.get(each.id)}</option>
      {/each}
    </select>
    {#if fits?.length}
      <label for="move-printing">{t('collection.move.printing')}</label>
      <select
        id="move-printing"
        bind:value={() => fit?.product_id, value => (picked = value)}
        required
      >
        {#each fits as each (each.product_id)}
          <option value={each.product_id}>{printingName(each.printing)}</option>
        {/each}
      </select>
      <label for="move-copies">{t('collection.record.copies')}</label>
      <input
        id="move-copies"
        type="number"
        min="1"
        max={held}
        step="1"
        bind:value={copies}
        required
      />
      <button>{t('collection.move.button')}</button>
    {:else if fits}
      <p class="small">{t('collection.move.none')}</p>
    {/if}
  </form>
</Panel>
