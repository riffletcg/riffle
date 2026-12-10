<!-- A purchase or a sale of a lot's copies, with the money paid or got for them, recorded in the ledger. -->
<script lang="ts">
  import type {Lot, Paid} from '#lib/collection.ts';
  import {t} from '#lib/words.ts';
  import Panel from '../Panel.svelte';

  interface Props {
    /** The lots copies can be bought into or sold from, in the order they are offered. */
    lots: Lot[];
    /** Each lot's name as a reader knows it, by the lot's id. */
    names: ReadonlyMap<string, string>;
    /** The currency offered first: the one the collection is valued in. */
    currency: string;
    /**
     * Records copies added to a lot or taken from it, with the money paid or
     * got for them, on a day, and says whether it was saved.
     */
    onrecord: (
      lot: Lot,
      qty: number,
      paid: Paid,
      date: string,
    ) => Promise<boolean>;
  }

  const {lots, names, currency, onrecord}: Props = $props();

  let chosen = $state<string>();
  let kind = $state<'bought' | 'sold'>('bought');
  let copies = $state(1);
  let amount = $state('');
  let money = $state<string>();
  let date = $state(new Date().toISOString().slice(0, 10));

  const lot = $derived(lots.find(each => each.id === chosen) ?? lots[0]);
  const held = $derived(lot?.quantity ?? 0);

  async function record(event: SubmitEvent) {
    event.preventDefault();
    const qty = kind === 'bought' ? copies : -copies;
    const paid = {amount: amount.trim(), currency: (money ?? currency).trim()};
    if (lot && (await onrecord(lot, qty, paid, date))) {
      amount = '';
    }
  }
</script>

<Panel title={t('collection.record.heading')} id="record">
  <p id="record-help" class="small">{t('collection.record.help')}</p>
  <form
    aria-labelledby="record"
    aria-describedby="record-help"
    onsubmit={record}
  >
    <label for="record-lot">{t('collection.record.lot')}</label>
    <select
      id="record-lot"
      bind:value={() => lot?.id, value => (chosen = value)}
      required
    >
      {#each lots as each (each.id)}
        <option value={each.id}>{names.get(each.id)}</option>
      {/each}
    </select>
    <fieldset>
      <legend>{t('collection.record.kind')}</legend>
      <label>
        <input
          type="radio"
          name="record-kind"
          value="bought"
          bind:group={kind}
        />
        {t('collection.record.bought')}
      </label>
      <label>
        <input type="radio" name="record-kind" value="sold" bind:group={kind} />
        {t('collection.record.sold')}
      </label>
    </fieldset>
    <label for="record-copies">{t('collection.record.copies')}</label>
    <input
      id="record-copies"
      type="number"
      min="1"
      max={kind === 'sold' ? held : undefined}
      step="1"
      bind:value={copies}
      required
    />
    <label for="record-amount">
      {kind === 'bought'
        ? t('collection.record.paid')
        : t('collection.record.got')}
    </label>
    <input
      id="record-amount"
      type="text"
      inputmode="decimal"
      pattern={'\\d{1,12}(\\.\\d{1,6})?'}
      aria-describedby="record-amount-help"
      bind:value={amount}
      required
    />
    <p id="record-amount-help" class="small">
      {t('collection.record.amountHelp')}
    </p>
    <label for="record-currency">{t('collection.currency')}</label>
    <input
      id="record-currency"
      type="text"
      autocapitalize="characters"
      pattern={'[A-Z][A-Z0-9_]{1,11}'}
      aria-describedby="record-currency-help"
      bind:value={() => money ?? currency, value => (money = value)}
      required
    />
    <p id="record-currency-help" class="small">
      {t('collection.record.currencyHelp')}
    </p>
    <label for="record-date">{t('collection.record.date')}</label>
    <input id="record-date" type="date" bind:value={date} required />
    <button>{t('collection.record.button')}</button>
  </form>
</Panel>
