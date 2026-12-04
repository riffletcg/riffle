<script lang="ts">
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="terms.title"
  description="terms.description"
  updated="2026-12-02"
  sections={[
    {heading: 'terms.use.heading', paragraphs: ['terms.use.body']},
    {heading: 'terms.code.heading', paragraphs: ['terms.code.body']},
    {heading: 'terms.property.heading', paragraphs: ['terms.property.body']},
    {heading: 'terms.warranty.heading', paragraphs: ['terms.warranty.body']},
    {heading: 'terms.changes.heading', paragraphs: ['terms.changes.body']},
  ]}
/>
