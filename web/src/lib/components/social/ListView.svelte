<!-- One list someone shared: who made it and when, its lines by section, what the reader's collection lacks of it and what that costs, a way to take it into the list editor, and a way to report it. -->
<script lang="ts">
  import {goto} from '$app/navigation';
  import {resolveStatic} from '#lib/paths.ts';
  import {isGame} from '#lib/games.ts';
  import type {Names} from '#lib/people.ts';
  import type {Account} from '#lib/saved.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../../routes/report/moderated.ts';
  import GameNotice from '../GameNotice.svelte';
  import Finishing from '../lists/Finishing.svelte';
  import Panel from '../Panel.svelte';
  import Compare from './Compare.svelte';
  import {
    about,
    comparedMarket,
    resolvedOf,
    sectionsOf,
    type Shared,
  } from './lists.ts';
  import PersonLink from './PersonLink.svelte';

  interface Props {
    list: Shared;
    /** The reader's account id, or nothing when they are signed out. */
    me?: string;
    names: Names;
    account?: Account;
    /** The search release the reader's collection is matched by. */
    search?: string;
    /** The market release what the reader lacks is priced from. */
    market?: string;
    vendors: Record<string, {name: string; market: string}>;
  }

  const {list, me, names, account, search, market, vendors}: Props = $props();

  let owned = $state<Map<string, number>>();
  const sections = $derived(sectionsOf(list.version));

  // A modified click opens the list editor in a new tab, empty; a plain one hands it the list.
  function edit(event: MouseEvent) {
    if (!(event.metaKey || event.ctrlKey || event.shiftKey)) {
      event.preventDefault();
      // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter
      void goto(resolveStatic('/lists'), {
        state: {list: list.version?.text ?? '', game: list.game},
      });
    }
  }
</script>

<p class="meta">
  {about(list)}
  <span>
    {t('social.list.by')}
    <PersonLink id={list.space_id} {me} {names} place="inside" />
  </span>
</p>

<p class="actions">
  {#if list.version}
    <!-- eslint-disable svelte/no-navigation-without-resolve -- resolveStatic is resolve, typed for a page with no parameter -->
    <a class="button quiet" href={resolveStatic('/lists')} onclick={edit}>
      {t('social.list.edit')}
    </a>
    <!-- eslint-enable svelte/no-navigation-without-resolve -->
  {/if}
  {#if list.shown_id && list.space_id !== me}
    <!-- eslint-disable svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
    <a
      href={reportHref({kind: 'lists.list', id: list.shown_id}, list.space_id)}
    >
      {t('social.report')}
    </a>
    <!-- eslint-enable svelte/no-navigation-without-resolve -->
  {/if}
</p>

<Panel title={t('social.list.lines')} id="lines">
  {#each sections as section (section.section)}
    <h3><bdi>{section.section}</bdi></h3>
    <ul>
      {#each section.entries as entry (entry.line)}
        <li>
          {t('social.list.line', {count: entry.count, name: entry.name})}
        </li>
      {/each}
    </ul>
  {:else}
    <p>{t('social.list.empty')}</p>
  {/each}
</Panel>

{#if list.version}
  <Compare
    {account}
    {search}
    games={[list.game]}
    onowned={read => (owned = read.get(list.game))}
  />
  <Finishing
    entries={resolvedOf(list.version)}
    {owned}
    release={market}
    market={comparedMarket}
    {vendors}
  />
{/if}

{#if isGame(list.game)}
  <GameNotice
    game={list.game}
    releases={[
      ...(search ? [`search/${search}`] : []),
      ...(market ? [`market/${market}`] : []),
    ]}
  />
{/if}

<style>
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--space-1);
    color: var(--color-text-muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  h3 {
    margin-block: var(--space-2) var(--space-1);
    font-size: var(--size-small);
  }

  h3:first-child {
    margin-block-start: 0;
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    font-variant-numeric: tabular-nums;
  }

  li {
    padding-block: var(--space-0-5);
  }

  li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }
</style>
