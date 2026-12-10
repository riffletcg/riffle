<!-- The account's personal tokens: each with what it reaches and until when, a form that makes one, and its secret shown the once it is made. -->
<script lang="ts">
  import {enhance} from '$app/forms';
  import type {Problem} from '#lib/problems.ts';
  import {reaches, scopeAreas} from '#lib/sharing.ts';
  import {t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';
  import Callout from '../Callout.svelte';
  import Refused from './Refused.svelte';
  import Scopes from './Scopes.svelte';
  import Section from './Section.svelte';

  interface Props {
    tokens: Array<{
      id: string;
      name: string;
      scopes: string[];
      created: Date;
      expires: Date;
      used?: Date;
      revoked?: Date;
    }>;
    /** The token just made, with the secret shown only now. */
    made?: {name: string; secret: string};
    problem?: Problem;
    passkeys: boolean;
  }

  const {tokens, made, problem, passkeys}: Props = $props();

  // How long a new token may work, in days; the service allows a year at most.
  const lifetimes = [30, 90, 180, 365];
</script>

<Section
  title={t('account.tokens.heading')}
  id="tokens"
  explain={t('account.tokens.explain')}
>
  {#if problem}
    <Refused {problem} {passkeys} />
  {/if}
  {#if made}
    <Callout tone="good">
      <p>{t('account.tokens.made', {name: made.name})}</p>
      <p><code class="secret">{made.secret}</code></p>
    </Callout>
  {/if}
  {#if tokens.length}
    <ul class="rows">
      {#each tokens as token (token.id)}
        <li>
          <p id="token-{token.id}">
            <strong>{token.name}</strong>
            {#if token.revoked}
              <Badge>
                {t('account.tokens.revoked', {revoked: token.revoked})}
              </Badge>
            {/if}
            <span class="detail">
              <Scopes scopes={token.scopes} />
            </span>
            <span class="detail">
              {t('account.tokens.about', {
                created: token.created,
                expires: token.expires,
              })}
              {#if token.used}
                {t('account.tokens.used', {used: token.used})}
              {/if}
            </span>
          </p>
          {#if !token.revoked}
            <form method="post" action="?/revokeToken" use:enhance>
              <input type="hidden" name="token" value={token.id} />
              <button class="danger" aria-describedby="token-{token.id}">
                {t('account.tokens.revoke')}
              </button>
            </form>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">{t('account.tokens.none')}</p>
  {/if}
  <form class="add" method="post" action="?/makeToken" use:enhance>
    <label for="token-name">{t('account.tokens.name')}</label>
    <input
      id="token-name"
      name="name"
      autocomplete="off"
      maxlength="100"
      required
    />
    <fieldset>
      <legend>{t('account.tokens.reach')}</legend>
      <div class="areas">
        {#each scopeAreas as area (area)}
          <label for="reach-{area}">{t('account.area', {area})}</label>
          <select id="reach-{area}" name="reach-{area}">
            {#each reaches as reach (reach)}
              <option value={reach}>{t('account.reach', {reach})}</option>
            {/each}
          </select>
        {/each}
      </div>
    </fieldset>
    <label for="token-days">{t('account.tokens.days')}</label>
    <select id="token-days" name="days">
      {#each lifetimes as days (days)}
        <option value={days} selected={days === 30}>
          {t('account.tokens.lifetime', {days})}
        </option>
      {/each}
    </select>
    <button>{t('account.tokens.make')}</button>
  </form>
</Section>

<style>
  .secret {
    overflow-wrap: anywhere;
    user-select: all;
  }

  .areas {
    display: grid;
    grid-template-columns: minmax(8rem, max-content) minmax(0, 14rem);
    gap: var(--space-1) var(--space-2);
    align-items: center;
  }

  .areas label,
  .areas select {
    margin: 0;
  }
</style>
