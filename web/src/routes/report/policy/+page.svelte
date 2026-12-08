<!-- The content policy. Its words are the `policy.*` messages in `messages/en/moderation.json`, and nowhere else. -->
<script lang="ts">
  import {resolve} from '$app/paths';
  import Document from '#lib/components/Document.svelte';
  import type {MessageKey} from '#lib/i18n.ts';
  import {t} from '#lib/words.ts';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  // How long the oldest held text has waited shows where the service says,
  // and the copyright agent once one is registered.
  const decisions = $derived<MessageKey[]>([
    'policy.decisions.body',
    ...(data.waited === undefined ? [] : ['policy.decisions.wait' as const]),
    'policy.decisions.staff',
  ]);
  const copyright = $derived<MessageKey[]>([
    'policy.copyright.body',
    'policy.copyright.counter',
    'policy.copyright.repeat',
    ...(data.agent ? ['policy.copyright.agent' as const] : []),
  ]);
</script>

<Document
  title="policy.title"
  description="policy.description"
  updated="2026-12-08"
  lead={['policy.lead']}
  values={{days: data.waited ?? 'none', ...data.agent}}
  sections={[
    {heading: 'policy.covers.heading', paragraphs: ['policy.covers.body']},
    {heading: 'policy.shown.heading', paragraphs: ['policy.shown.body']},
    {heading: 'policy.reports.heading', paragraphs: ['policy.reports.body']},
    {heading: 'policy.decisions.heading', paragraphs: decisions},
    {heading: 'policy.blocks.heading', paragraphs: ['policy.blocks.body']},
    {heading: 'policy.copyright.heading', paragraphs: copyright},
    {
      heading: 'policy.complaints.heading',
      paragraphs: ['policy.complaints.body', 'policy.complaints.authorities'],
    },
  ]}
>
  <nav aria-label={t('policy.ways')}>
    <ul>
      <li><a href={resolve('/report/copyright')}>{t('copyright.title')}</a></li>
      <li>
        <a href={resolve('/report/counter')}>{t('counterNotice.title')}</a>
      </li>
      <li><a href={resolve('/report/blocks')}>{t('blocks.title')}</a></li>
    </ul>
  </nav>
</Document>
