<!-- Where a group's event stands, in words and the tone of its stage. -->
<script lang="ts" module>
  import type {Tone} from '#lib/components/Badge.svelte';

  const tones: Record<string, Tone> = {
    open: 'good',
    running: 'brand',
    done: 'neutral',
  };
</script>

<script lang="ts">
  import {eventStates, type GroupEvent} from '#lib/events.ts';
  import {t} from '#lib/words.ts';
  import Status from './Status.svelte';

  interface Props {
    state: GroupEvent['state'];
  }

  const {state}: Props = $props();
</script>

<Status tone={tones[state] ?? 'good'}>
  {t(eventStates[state] ?? 'events.state.open')}
</Status>
