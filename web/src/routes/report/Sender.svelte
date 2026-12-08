<!--
  Who sends a copyright notice or a counter-notice, as the law asks it of
  them: their name, postal address, and phone, the statements they make, each
  ticked, and their full name typed as their signature. Each part is a field
  of the form's `Fields`.
-->
<script lang="ts">
  import type {MessageKey} from '#lib/i18n.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    /** The statements the sender ticks, each by the name the service reads it by. */
    statements: Array<{name: string; words: MessageKey}>;
    /** What Riffle does with the sender's email address, when the form asks for one. */
    emailHelp?: MessageKey;
  }

  const {statements, emailHelp}: Props = $props();
</script>

<div>
  <label for="name">{t('sender.name')}</label>
  <input id="name" name="name" autocomplete="name" maxlength="200" required />
</div>
<div>
  <label for="phone">{t('sender.phone')}</label>
  <input
    id="phone"
    name="phone"
    type="tel"
    autocomplete="tel"
    maxlength="200"
    required
  />
</div>
{#if emailHelp}
  <div>
    <label for="email">{t('sender.email')}</label>
    <input
      id="email"
      name="email"
      type="email"
      autocomplete="email"
      maxlength="200"
      aria-describedby="email-help"
      required
    />
  </div>
  <p id="email-help" class="small wide">{t(emailHelp)}</p>
{/if}
<div class="wide">
  <label for="address">{t('sender.address')}</label>
  <textarea
    id="address"
    name="address"
    autocomplete="street-address"
    maxlength="500"
    required></textarea>
</div>
<fieldset class="wide" aria-describedby="statements-help">
  <legend>{t('sender.statements')}</legend>
  <p id="statements-help" class="small">{t('sender.statementsHelp')}</p>
  {#each statements as statement (statement.name)}
    <label>
      <input type="checkbox" name={statement.name} value="yes" required />
      {t(statement.words)}
    </label>
  {/each}
</fieldset>
<div class="wide">
  <label for="signature">{t('sender.signature')}</label>
  <input
    id="signature"
    name="signature"
    autocomplete="name"
    maxlength="200"
    aria-describedby="signature-help"
    required
  />
</div>
<p id="signature-help" class="small wide">{t('sender.signatureHelp')}</p>

<style>
  /* A statement runs to several lines, so its box stays beside the first. */
  fieldset label {
    align-items: start;
    margin-block-end: var(--space-1);
  }

  fieldset input {
    flex: none;
    margin-block-start: 0.2em;
  }
</style>
