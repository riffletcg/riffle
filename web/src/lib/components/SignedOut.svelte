<!-- What a page kept with an account shows a reader who is not signed in: why, and the way to sign in. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import EmptyState from './EmptyState.svelte';
  import type {IconName} from './Icon.svelte';
  import {t} from '#lib/words.ts';

  interface Props {
    icon: IconName;
    /** What the page keeps, and that signing in shows it. */
    title: string;
    /** A sentence more, such as what happens without an account. */
    note?: string;
  }

  const {icon, title, note}: Props = $props();
</script>

{#snippet written()}
  <p>{note}</p>
{/snippet}

{#snippet actions()}
  <a class="button" href={resolve('/sign-in')}>{t('signIn.title')}</a>
{/snippet}

<EmptyState {icon} {title} children={note ? written : undefined} {actions} />
