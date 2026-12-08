<script lang="ts">
  import Message from '#lib/components/Message.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="accessibility.title"
  description="accessibility.description"
  sections={[
    {
      heading: 'accessibility.how.heading',
      paragraphs: ['accessibility.how.body'],
    },
    {
      heading: 'accessibility.now.heading',
      paragraphs: ['accessibility.now.body'],
    },
    {
      heading: 'accessibility.report.heading',
      paragraphs: ['accessibility.report.body'],
    },
  ]}
>
  <Callout tone="info" icon="check">
    <p><Message id="accessibility.standard" /></p>
  </Callout>
</Document>
