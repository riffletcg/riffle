<script lang="ts">
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="privacy.title"
  description="privacy.description"
  updated="2026-12-02"
  lead={['privacy.summary']}
  sections={[
    {heading: 'privacy.who.heading', paragraphs: ['privacy.who.body']},
    {heading: 'privacy.browser.heading', paragraphs: ['privacy.browser.body']},
    {heading: 'privacy.host.heading', paragraphs: ['privacy.host.body']},
    {heading: 'privacy.others.heading', paragraphs: ['privacy.others.body']},
    {heading: 'privacy.links.heading', paragraphs: ['privacy.links.body']},
    {heading: 'privacy.changes.heading', paragraphs: ['privacy.changes.body']},
  ]}
/>
