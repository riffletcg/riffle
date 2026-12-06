<script lang="ts">
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="accessibility.title"
  description="accessibility.description"
  lead={['accessibility.standard']}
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
/>
