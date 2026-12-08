<script lang="ts">
  import Message from '#lib/components/Message.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="privacy.title"
  description="privacy.description"
  updated="2026-12-07"
  sections={[
    {heading: 'privacy.who.heading', paragraphs: ['privacy.who.body']},
    {heading: 'privacy.browser.heading', paragraphs: ['privacy.browser.body']},
    {heading: 'privacy.host.heading', paragraphs: ['privacy.host.body']},
    {heading: 'privacy.others.heading', paragraphs: ['privacy.others.body']},
    {heading: 'privacy.links.heading', paragraphs: ['privacy.links.body']},
    {heading: 'privacy.changes.heading', paragraphs: ['privacy.changes.body']},
  ]}
>
  <Callout tone="good" icon="promises">
    <p><Message id="privacy.summary" /></p>
    <p><Message id="privacy.account" /></p>
  </Callout>
</Document>
