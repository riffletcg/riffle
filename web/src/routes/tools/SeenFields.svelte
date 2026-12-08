<!-- The fields that say how many cards a player has seen: the deck, the opening hand, the turn, and who goes first. -->
<script lang="ts" module>
  import {t} from '#lib/words.ts';
  import {orders, type Form} from './calculators.ts';
  import Field from './Field.svelte';

  export {seenFields};
</script>

{#snippet seenFields(form: Form)}
  <!-- The game the tools were opened from, kept as the form is sent. -->
  <input type="hidden" name="game" value={form.game} />
  <Field name="deck" label={t('tools.deck')} bind:value={form.deck} />
  <Field name="hand" label={t('tools.hand')} bind:value={form.hand} />
  <Field
    name="turn"
    label={t('tools.turn')}
    note={t('tools.turnNote')}
    min={1}
    bind:value={form.turn}
  />
  <Field
    name="order"
    label={t('tools.order')}
    options={orders.map(order => ({
      value: order,
      label: t('tools.order.name', {order}),
    }))}
    bind:value={form.order}
  />
{/snippet}
