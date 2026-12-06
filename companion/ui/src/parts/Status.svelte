<script lang="ts">
  import type {Client, View} from '../lib/types.ts';
  import {t, type MessageKey} from '../lib/words.ts';

  const {view}: {view: View} = $props();

  const standing = (client: Client) =>
    t(`status.${client.state}`, {
      path: client.log ?? '',
      detail: client.detail ?? '',
    });
  const name = (client: Client) => t(`client.${client.client}` as MessageKey);
</script>

<section id="status" aria-labelledby="status-heading">
  <h2 id="status-heading">{t('status.heading')}</h2>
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
        {t('status.unverified')}
      </p>
    {/if}
  {/each}
</section>
