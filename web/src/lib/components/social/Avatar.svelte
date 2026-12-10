<!-- The picture a profile shows, from the service's fixed set; drawn beside the name it belongs to, so it says nothing of its own. -->
<script lang="ts" module>
  import type {MessageKey} from '#lib/i18n.ts';
  import type {Avatar} from '#lib/people.ts';

  /** Each picture's name, as a choice of one is labelled. */
  export const avatarWords: Record<Avatar, MessageKey> = {
    plain: 'social.avatar.plain',
    sun: 'social.avatar.sun',
    moon: 'social.avatar.moon',
    leaf: 'social.avatar.leaf',
    wave: 'social.avatar.wave',
    flame: 'social.avatar.flame',
    stone: 'social.avatar.stone',
    star: 'social.avatar.star',
  };

  /** Each picture as a line drawing, in the drawings' own style. */
  const drawings: Record<Avatar, string> = {
    plain: 'M20 12a8 8 0 1 1-16 0 8 8 0 0 1 16 0Z',
    sun: 'M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0ZM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4',
    moon: 'M19.5 14.5A8 8 0 1 1 9.5 4.5a6.5 6.5 0 0 0 10 10Z',
    leaf: 'M5 19c0-8 5-14 14-14 0 9-6 14-14 14ZM5 19l8-8',
    wave: 'M3 10c2-3 4-3 6 0s4 3 6 0 4-3 6 0M3 16c2-3 4-3 6 0s4 3 6 0 4-3 6 0',
    flame:
      'M12 21c-3.5 0-6-2.5-6-6 0-4 4-6 4-11 3 2 4.5 4.5 4.5 7 1-.8 1.8-1.8 2-3 1.5 1.8 1.5 4.5 1.5 7 0 3.5-2.5 6-6 6Z',
    stone: 'M4.5 16 7 8.5l6-3 5.5 3 1.5 7.5-4.5 3h-7Z',
    star: 'M12 3.5l2.6 5.4 5.9.8-4.3 4.1 1 5.8L12 16.8l-5.2 2.8 1-5.8-4.3-4.1 5.9-.8Z',
  };
</script>

<script lang="ts">
  import {isAvatar} from '#lib/people.ts';

  interface Props {
    /** The picture's name; one the site has no drawing for is drawn plain. */
    name: string;
    /** The width and height, in pixels. */
    size?: number;
  }

  const {name, size = 48}: Props = $props();
</script>

<svg
  class="avatar"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  aria-hidden="true"
  focusable="false"
>
  <path d={drawings[isAvatar(name) ? name : 'plain']} />
</svg>

<style>
  .avatar {
    flex: none;
    padding: 12%;
    border-radius: 50%;
    background: var(--color-tint);
    fill: none;
    stroke: var(--color-link);
    stroke-width: 1.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
</style>
