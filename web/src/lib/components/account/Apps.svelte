<!--
  The outside apps the account let act for it, each with what it reaches and
  a way to revoke it; the switches that make private sets readable by
  Riffle's service; and every set that is readable, by a switch or an app's
  grant, each with a way to take that back.
-->
<script lang="ts">
  import {enhance} from '$app/forms';
  import type {Problem} from '#lib/problems.ts';
  import {keepReadable} from '#lib/saved.ts';
  import {
    namesProvider,
    readableSwitches,
    type ReadableSwitch,
  } from '#lib/sharing.ts';
  import {t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';
  import Refused from './Refused.svelte';
  import Scopes from './Scopes.svelte';
  import Section from './Section.svelte';

  interface Props {
    apps: Array<{
      id: string;
      name?: string;
      uri?: string;
      /** Whether Riffle has checked the app. */
      verified: boolean;
      client: string;
      resource: string;
      scopes: string[];
      created: Date;
      used?: Date;
      revoked?: Date;
    }>;
    readable: Array<{set: string; since: Date}>;
    switches: Array<{name: ReadableSwitch; on: boolean}>;
    /** The company a model's requests are sent to, while there is one. */
    provider?: string;
    problem?: Problem;
    passkeys: boolean;
  }

  const {apps, readable, switches, provider, problem, passkeys}: Props =
    $props();

  // A switch that names a provider is off for good while there is none.
  const unavailable = (name: ReadableSwitch) =>
    namesProvider(name) && !provider;

  // An unlocked tab sends what is now readable as it is from its next sync on.
  $effect(() => {
    keepReadable(readable.map(shown => shown.set));
  });
</script>

<Section
  title={t('account.apps.heading')}
  id="apps"
  explain={t('account.apps.explain')}
>
  {#if problem}
    <Refused {problem} {passkeys} />
  {/if}
  {#if apps.length}
    <ul class="rows">
      {#each apps as app (app.id)}
        <li>
          <p id="app-{app.id}">
            <strong>{app.name ?? app.client}</strong>
            {#if !app.verified}
              <Badge tone="warning">{t('account.apps.unverified')}</Badge>
            {/if}
            {#if app.revoked}
              <Badge>{t('account.apps.revoked', {revoked: app.revoked})}</Badge>
            {/if}
            <span class="detail">
              {t('account.apps.about', {
                resource: t('account.resource', {resource: app.resource}),
                created: app.created,
              })}
              {#if app.used}
                {t('account.apps.used', {used: app.used})}
              {/if}
            </span>
            <span class="detail"><Scopes scopes={app.scopes} /></span>
            {#if app.uri}
              <span class="detail">
                {t('account.apps.uri', {uri: app.uri})}
              </span>
            {/if}
          </p>
          {#if !app.revoked}
            <form method="post" action="?/revokeGrant" use:enhance>
              <input type="hidden" name="grant" value={app.id} />
              <button class="danger" aria-describedby="app-{app.id}">
                {t('account.apps.revoke')}
              </button>
            </form>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">{t('account.apps.none')}</p>
  {/if}
  {#each switches as readableSwitch (readableSwitch.name)}
    <form
      class="add"
      method="post"
      action={readableSwitch.on ? '?/unreadable' : '?/readable'}
      use:enhance
    >
      <h3 id="switch-{readableSwitch.name}">
        {t('account.readable.switch.heading', {name: readableSwitch.name})}
        {#if readableSwitch.on}
          <Badge tone="good">{t('account.readable.switch.on')}</Badge>
        {:else}
          <Badge>{t('account.readable.switch.off')}</Badge>
        {/if}
      </h3>
      {#if unavailable(readableSwitch.name)}
        <p>{t('account.readable.suggestions.unavailable')}</p>
      {:else}
        <p>
          {t(readableSwitches[readableSwitch.name].words, {
            provider: provider ?? '',
          })}
        </p>
      {/if}
      {#if readableSwitch.on || !unavailable(readableSwitch.name)}
        <input type="hidden" name="switch" value={readableSwitch.name} />
        <button
          class:quiet={readableSwitch.on}
          aria-describedby="switch-{readableSwitch.name}"
        >
          {t('account.readable.switch.button', {
            name: readableSwitch.name,
            on: String(readableSwitch.on),
          })}
        </button>
      {/if}
    </form>
  {/each}
  {#if readable.length}
    <div class="add">
      <h3 id="readable">{t('account.readable.heading')}</h3>
      <p>{t('account.readable.explain')}</p>
      <ul class="rows">
        {#each readable as shown (shown.set)}
          <li>
            <p id="readable-{shown.set}">
              {t('account.readable.set', {set: shown.set})}
              <span class="detail">
                {t('account.readable.since', {since: shown.since})}
              </span>
            </p>
            <form method="post" action="?/unreadable" use:enhance>
              <input type="hidden" name="set" value={shown.set} />
              <button class="quiet" aria-describedby="readable-{shown.set}">
                {t('account.readable.stop')}
              </button>
            </form>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
</Section>

<style>
  h3 {
    margin-block: 0 var(--space-0-5);
    font-size: var(--size-text);
  }

  .add > p {
    color: var(--color-text-muted);
    font-size: var(--size-small);
  }

  .add .rows > li {
    padding-inline: 0;
  }
</style>
