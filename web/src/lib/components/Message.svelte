<script lang="ts">
  import {resolve} from '$app/paths';
  import {page} from '$app/state';
  import type {MessageKey, Values} from '#lib/i18n.ts';
  import {linkedFiles, linkedPages} from '#lib/navigation.ts';
  import {links, mailboxes} from '#lib/site.ts';

  interface Props {
    /** The message to show. */
    id: MessageKey;
    values?: Values;
    /** A class for the message's links, such as `button` to draw one as a button. */
    linkClass?: string;
  }

  const {id, values, linkClass}: Props = $props();

  // A tag in a message names where its words link to: one of the outside
  // addresses, or one of the site's own files or pages.
  const targets: Record<string, string> = {
    ...links,
    ...linkedFiles,
    ...Object.fromEntries(
      Object.entries(linkedPages).map(([tag, path]) => [tag, resolve(path)]),
    ),
  };
  // Any message may name the addresses people write to.
  const addresses = {
    supportAddress: mailboxes.support,
    legalAddress: mailboxes.legal,
  };
  const parts = $derived(
    page.data.messages.parts(id, Object.keys(targets), {
      ...addresses,
      ...values,
    }),
  );
</script>

{#each parts as part, index (index)}
  {#if typeof part === 'string'}
    {part}
  {:else}
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- each target is an outside address, a file, or an already resolved page -->
    <a class={linkClass} href={targets[part.tag]}>{part.text}</a>
  {/if}
{/each}
