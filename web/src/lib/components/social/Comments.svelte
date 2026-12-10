<!-- The comments on a thing, oldest first: each with its author, a Report link on another's and a Delete button on the reader's own, and a form to write one for a reader signed in. -->
<script lang="ts">
  import {enhance} from '$app/forms';
  import type {Comment, Names} from '#lib/people.ts';
  import type {Problem} from '#lib/problems.ts';
  import {t} from '#lib/words.ts';
  import {reportHref} from '../../../routes/report/moderated.ts';
  import Callout from '../Callout.svelte';
  import Panel from '../Panel.svelte';
  import Refusal from '../Refusal.svelte';
  import PersonLink from './PersonLink.svelte';

  interface Props {
    /** The kind of thing, as the service names it, such as `social.profile`. */
    kind: string;
    id: string;
    comments: Comment[];
    /** The reader's account id, or nothing when they are signed out. */
    me?: string;
    names: Names;
    /** Why the service would not give the comments, when it would not. */
    refused?: Problem;
    /** The address of the next page of comments, when there is one. */
    more?: string;
  }

  const {kind, id, comments, me, names, refused, more}: Props = $props();

  // Comments stay closed until the content policy is in place, and a page then says only that.
  const closed = $derived(refused?.code === 'social.comments_off');
</script>

<Panel title={t('social.comments')} id="comments">
  {#if closed}
    <p>{t('social.comments.closed')}</p>
  {:else if refused}
    <Refusal problem={refused} />
  {:else}
    {#if comments.length}
      <ol class="comments" aria-labelledby="comments">
        {#each comments as comment (comment.comment_id)}
          <li>
            <p class="small">
              <PersonLink id={comment.author_id} {me} {names} />
              <time datetime={comment.created_at}>
                {t('social.comments.when', {
                  at: new Date(comment.created_at),
                })}
              </time>
            </p>
            <p class="body">{comment.body}</p>
            {#if comment.state !== 'shown'}
              <Callout tone="warning" compact>
                {t(
                  comment.state === 'held'
                    ? 'social.comments.held'
                    : 'social.comments.hidden',
                )}
              </Callout>
            {/if}
            {#if comment.author_id === me}
              <form method="post" action="?/uncomment" use:enhance>
                <input
                  type="hidden"
                  name="comment"
                  value={comment.comment_id}
                />
                <button class="danger">{t('social.comments.delete')}</button>
              </form>
            {:else}
              <!-- eslint-disable svelte/no-navigation-without-resolve -- reportHref resolves the report page -->
              <a
                href={reportHref(
                  {kind: 'social.comment', id: comment.comment_id},
                  comment.author_id,
                )}
              >
                {t('social.report')}
              </a>
              <!-- eslint-enable svelte/no-navigation-without-resolve -->
            {/if}
          </li>
        {/each}
      </ol>
      {#if more}
        <!-- eslint-disable svelte/no-navigation-without-resolve -- this page’s own address, with another query -->
        <p><a href={more}>{t('social.comments.more')}</a></p>
        <!-- eslint-enable svelte/no-navigation-without-resolve -->
      {/if}
    {:else}
      <p>{t('social.comments.none')}</p>
    {/if}
    {#if me}
      <form method="post" action="?/comment" use:enhance>
        <input type="hidden" name="kind" value={kind} />
        <input type="hidden" name="id" value={id} />
        <label for="comment">{t('social.comments.write')}</label>
        <textarea id="comment" name="body" maxlength="4000" required></textarea>
        <button>{t('social.comments.post')}</button>
      </form>
    {:else}
      <p class="small">{t('social.comments.signIn')}</p>
    {/if}
  {/if}
</Panel>

<style>
  .comments {
    max-inline-size: none;
    margin: 0 0 var(--space-2);
    padding: 0;
    list-style: none;
  }

  .comments li {
    padding-block: var(--space-1-5);
  }

  .comments li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .comments p {
    margin: 0 0 var(--space-1);
  }

  .comments form {
    margin: 0;
  }

  .small {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .body {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  textarea {
    min-block-size: 6rem;
    font-family: var(--font-text);
  }
</style>
