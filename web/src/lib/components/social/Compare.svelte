<!-- Offers to compare what a page shows with the reader's collection, unlocking their saved data in this tab first when it is locked, and hands the page the copies of each item they hold. -->
<script lang="ts">
  import {onMount} from 'svelte';
  import {isUnlocked, type Account} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import Unlock from '../Unlock.svelte';
  import {ownedByGame} from './lists.ts';

  interface Props {
    /** The account signed in, when one is. */
    account?: Account;
    /** The search release the collection's printings are matched to their cards by. */
    search?: string;
    /** The games whose cards are compared. */
    games: string[];
    /** Called with the copies of each item held, by game, once they are read. */
    onowned: (owned: Map<string, Map<string, number>>) => void;
  }

  const {account, search, games, onowned}: Props = $props();

  let step = $state<'offered' | 'unlocking' | 'reading' | 'read' | 'failed'>(
    'offered',
  );
  let scripts = $state(false);

  onMount(() => {
    scripts = true;
    if (account && isUnlocked(account)) {
      void read();
    }
  });

  async function read() {
    step = 'reading';
    try {
      onowned(await ownedByGame([...new Set(games)], search!));
      step = 'read';
    } catch {
      step = 'failed';
    }
  }
</script>

{#if account && search && scripts && games.length}
  <div class="compare">
    {#if step === 'offered'}
      <button class="quiet" onclick={() => (step = 'unlocking')}>
        {t('social.compare')}
      </button>
    {:else if step === 'unlocking'}
      <Unlock {account} level={3} onunlocked={read} />
    {/if}
    <p role="status" class="small">
      {#if step === 'reading'}
        {t('social.compare.reading')}
      {:else if step === 'read'}
        {t('social.compare.read')}
      {:else if step === 'failed'}
        {t('social.compare.failed')}
      {/if}
    </p>
  </div>
{/if}

<style>
  .compare {
    margin-block-end: var(--space-2);
  }

  .compare p {
    margin: var(--space-1) 0 0;
  }
</style>
