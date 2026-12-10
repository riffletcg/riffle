<!-- How many people like a thing, and for a reader signed in, a button that likes it or takes the like back. -->
<script lang="ts">
  import {enhance} from '$app/forms';
  import type {Likes} from '#lib/people.ts';
  import {t} from '#lib/words.ts';

  interface Props {
    /** The kind of thing, as the service names it, such as `social.profile`. */
    kind: string;
    id: string;
    likes: Likes;
    signedIn: boolean;
    /** What the reader likes, said to a screen reader on the button. */
    what: string;
  }

  const {kind, id, likes, signedIn, what}: Props = $props();
</script>

<div class="likes">
  <span>{t('social.likes', {count: likes.count})}</span>
  {#if signedIn}
    <form
      method="post"
      action={likes.liked ? '?/unlike' : '?/like'}
      use:enhance={() =>
        ({update}) =>
          update({reset: false})}
    >
      <input type="hidden" name="kind" value={kind} />
      <input type="hidden" name="id" value={id} />
      <button class="quiet" aria-pressed={likes.liked}>
        {t('social.like')}
        <span class="visually-hidden">{what}</span>
      </button>
    </form>
  {/if}
</div>

<style>
  .likes {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }

  .likes form {
    margin: 0;
  }
</style>
