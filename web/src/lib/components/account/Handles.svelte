<!--
  The handles the account claimed in sources' public results: each hidden at
  once, with the code that proves it is the reader's and the profile page it
  goes on, until the service finds the code there; a way to check the code
  and to give the claim up; and a form that claims another at a source whose
  handles can be checked, or at any source named while none can be yet.
-->
<script lang="ts">
  import {enhance} from '$app/forms';
  import {games, isGame} from '#lib/games.ts';
  import type {Problem} from '#lib/problems.ts';
  import {list, t} from '#lib/words.ts';
  import Badge from '../Badge.svelte';
  import Refusal from '../Refusal.svelte';
  import Section from './Section.svelte';

  interface Props {
    claims: Array<{
      id: string;
      source: string;
      handle: string;
      proof: string;
      verified: boolean;
      claimed: Date;
    }>;
    /**
     * The sources a claim can be checked at, each with its games and the
     * address of a player's profile page, `{handle}` where the handle goes;
     * none before the service serves a players release.
     */
    sources?: Array<{
      source: string;
      title: string;
      games: string[];
      profile_url: string;
    }>;
    /** Whether the service found a claim's code just now. */
    verified: boolean;
    problem?: Problem;
  }

  const {claims, sources, verified, problem}: Props = $props();

  const bySource = $derived(new Map(sources?.map(each => [each.source, each])));

  /** A game's name, or its id where the site has no pages for it. */
  const gameName = (game: string) =>
    isGame(game) ? t(games[game].name) : game;

  /** A source's own name, or its id where it is not one a claim can be checked at. */
  const sourceName = (source: string) => bySource.get(source)?.title ?? source;

  /** The profile page at a claim's source that the claim's code goes on, where the source has one. */
  const profilePage = (claim: {source: string; handle: string}) =>
    bySource
      .get(claim.source)
      ?.profile_url.replace('{handle}', encodeURIComponent(claim.handle));
</script>

<Section
  title={t('account.handles.heading')}
  id="handles"
  explain={t('account.handles.explain')}
>
  {#if problem}
    <Refusal {problem} />
  {/if}
  <p role="status" class="none" class:shown={verified}>
    {#if verified}{t('account.handles.verified')}{/if}
  </p>
  {#if claims.length}
    <ul class="rows">
      {#each claims as claim (claim.id)}
        <li>
          <p id="claim-{claim.id}">
            <strong>
              {t('account.handles.claim', {
                handle: claim.handle,
                source: sourceName(claim.source),
              })}
            </strong>
            {#if claim.verified}
              <Badge tone="good">{t('account.handles.shown')}</Badge>
            {:else}
              <Badge>{t('account.handles.hidden')}</Badge>
            {/if}
            <span class="detail">
              {t('account.handles.claimed', {claimed: claim.claimed})}
            </span>
            {#if !claim.verified}
              {@const profile = profilePage(claim)}
              <span class="detail">
                {t('account.handles.proof', {source: sourceName(claim.source)})}
                <code class="proof">{claim.proof}</code>
              </span>
              {#if profile}
                <span class="detail">
                  {t('account.handles.page')}
                  <a class="page" href={profile} rel="external noopener">
                    {profile}
                  </a>
                </span>
              {/if}
            {/if}
          </p>
          <div class="actions">
            {#if !claim.verified}
              <form method="post" action="?/verifyHandle" use:enhance>
                <input type="hidden" name="claim" value={claim.id} />
                <button class="quiet" aria-describedby="claim-{claim.id}">
                  {t('account.handles.check')}
                </button>
              </form>
            {/if}
            <form method="post" action="?/dropHandle" use:enhance>
              <input type="hidden" name="claim" value={claim.id} />
              <button class="danger" aria-describedby="claim-{claim.id}">
                {t('account.handles.drop')}
              </button>
            </form>
          </div>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="none">{t('account.handles.none')}</p>
  {/if}
  <form class="add" method="post" action="?/claimHandle" use:enhance>
    <label for="claim-source">{t('account.handles.source')}</label>
    {#if sources?.length}
      <select
        id="claim-source"
        name="source"
        required
        aria-describedby="claim-source-help"
      >
        {#each sources as each (each.source)}
          <option value={each.source}>
            {t('account.handles.sourceName', {
              title: each.title,
              games: list(each.games.map(gameName)),
            })}
          </option>
        {/each}
      </select>
      <p id="claim-source-help" class="small">
        {t('account.handles.sourcesHelp')}
      </p>
    {:else}
      <input
        id="claim-source"
        name="source"
        autocomplete="off"
        maxlength="40"
        pattern="[a-z0-9_\-]+"
        required
        aria-describedby="claim-source-help"
      />
      <p id="claim-source-help" class="small">
        {t('account.handles.unchecked')}
        {t('account.handles.sourceHelp')}
      </p>
    {/if}
    <label for="claim-handle">{t('account.handles.handle')}</label>
    <input
      id="claim-handle"
      name="handle"
      autocomplete="off"
      maxlength="100"
      required
    />
    <button>{t('account.handles.make')}</button>
  </form>
</Section>

<style>
  .proof {
    overflow-wrap: anywhere;
    user-select: all;
  }

  .page {
    overflow-wrap: anywhere;
  }

  [role='status']:not(.shown) {
    display: none;
  }
</style>
