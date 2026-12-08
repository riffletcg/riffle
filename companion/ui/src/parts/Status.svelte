<script lang="ts">
  import {heldLog} from '../lib/backend.ts';
  import {download} from '../lib/download.ts';
  import type {Client, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';

  const {view}: {view: View} = $props();

  let failed = $state<string | null>(null);

  const standing = (client: Client) =>
    t(`status.${client.state}`, {
      path: client.log ?? '',
      detail: client.detail ?? '',
    });
  const name = (client: Client) => t(`client.${client.client}` as MessageKey);

  /** Offers the logs of a version not yet checked, to keep. */
  function keep(client: Client): void {
    failed = null;
    heldLog(client.client).then(
      text => {
        const version = client.client_version ?? 'unknown';
        download(`${client.client}-${version}.log`, text, 'text/plain');
      },
      reason => {
        failed = t('privacy.failed', {reason: String(reason)});
      },
    );
  }
</script>

<section id="status" aria-labelledby="status-heading">
  <h2 id="status-heading">{t('status.heading')}</h2>
  {#if failed}
    <p role="alert">{failed}</p>
  {/if}
  {#each view.clients as client (client.client)}
    <h3>{name(client)}</h3>
    <p>{standing(client)}</p>
    {#if client.detailed_logs_off}
      <p role="status">{t('status.detailed_logs_off')}</p>
    {/if}
    {#if client.state === 'following'}
      <p class="explain">
        {t('status.read', {lines: client.lines, unknown: client.unknown})}
        {#if client.client_version}
          {t('status.version', {version: client.client_version})}
        {/if}
        {#if client.standing}
          {t(`status.${client.standing}`)}
        {/if}
      </p>
    {/if}
    {#if client.standing === 'unverified' || client.held > 0}
      <p class="explain">{t('status.held', {held: client.held})}</p>
      <button type="button" onclick={() => keep(client)}>
        {t('status.download')}
      </button>
    {/if}
  {/each}
</section>
