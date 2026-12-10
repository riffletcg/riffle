<script lang="ts">
  import {setLog, setTournamentMode} from '../lib/backend.ts';
  import type {Client, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';
  import Wide from './Wide.svelte';

  const {view}: {view: View} = $props();

  let failed = $state<string | null>(null);
  const named = $state<Record<string, string>>({});

  const readable = $derived(
    view.clients.filter(client => client.allowed.read_log),
  );
  const overlays = $derived(
    view.clients.some(client => client.allowed.live.allowed),
  );
  const name = (client: Client) => t(`client.${client.client}` as MessageKey);

  /** Does one thing the person asked for, and says so if it could not be done. */
  function ask(done: Promise<void>): void {
    failed = null;
    done.catch(reason => {
      failed = String(reason);
    });
  }

  function saveLog(event: {preventDefault(): void}, client: Client): void {
    event.preventDefault();
    const path = (named[client.client] ?? '').trim();
    ask(setLog(client.client, path || null));
  }
</script>

<section id="privacy" aria-labelledby="privacy-heading">
  <h2 id="privacy-heading">{t('privacy.heading')}</h2>
  <p>{t('privacy.rules')}</p>
  {#if failed}
    <p role="alert">{t('privacy.failed', {reason: failed})}</p>
  {/if}

  <Wide caption={t('privacy.paths.caption')}>
    <thead>
      <tr>
        <th scope="col">{t('privacy.paths.path')}</th>
        <th scope="col">{t('privacy.paths.what')}</th>
        <th scope="col">{t('privacy.paths.use')}</th>
      </tr>
    </thead>
    <tbody>
      {#each view.paths as opened (opened.path)}
        <tr>
          <td class="path">{opened.path}</td>
          <td>{t(`privacy.what.${opened.what}`)}</td>
          <td>
            {opened.written
              ? t('privacy.paths.written')
              : t('privacy.paths.read')}
          </td>
        </tr>
      {/each}
    </tbody>
  </Wide>

  <h3>{t('privacy.log.heading')}</h3>
  {#each readable as client (client.client)}
    <p>
      <span class="path">{client.log}</span><br />
      {client.log_named ? t('status.named') : t('status.usual')}
    </p>
    <form onsubmit={event => saveLog(event, client)}>
      <label for="log-{client.client}">
        {t('privacy.log.label', {client: name(client)})}
      </label>
      <input
        id="log-{client.client}"
        type="text"
        autocomplete="off"
        spellcheck="false"
        aria-describedby="log-hint-{client.client}"
        bind:value={named[client.client]}
      />
      <p class="hint" id="log-hint-{client.client}">
        {t('privacy.log.hint')}
      </p>
      <button type="submit">{t('privacy.log.save')}</button>
      {#if client.log_named}
        <button type="button" onclick={() => ask(setLog(client.client, null))}>
          {t('privacy.log.usual')}
        </button>
      {/if}
    </form>
  {/each}

  <h3>{t('privacy.sharing.heading')}</h3>
  <p>
    {view.sharing.chosen && view.sharing.signed_in
      ? t('privacy.sharing.on', {waiting: view.sharing.waiting})
      : t('privacy.sharing.off')}
  </p>

  <h3>{t('privacy.overlay.heading')}</h3>
  {#if overlays}
    <div class="switch">
      <input
        id="tournament-mode"
        type="checkbox"
        checked={view.tournament_mode}
        aria-describedby="tournament-mode-hint"
        onchange={event => ask(setTournamentMode(event.currentTarget.checked))}
      />
      <label for="tournament-mode">{t('privacy.overlay.tournament')}</label>
    </div>
    <p class="hint" id="tournament-mode-hint">
      {t('privacy.overlay.explain')}
    </p>
  {:else}
    <p>{t('privacy.overlay.forbidden')}</p>
  {/if}

  <h3>{t('about.heading')}</h3>
  <p>
    {t('about.versions', {
      companion: view.companion_version,
      core: view.core_version,
    })}
    {t('about.free')}
  </p>
  <p>{t('about.accessibility')}</p>
  <p class="explain">{t('about.wizards')}</p>
</section>
