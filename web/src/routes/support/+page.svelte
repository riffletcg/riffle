<script lang="ts">
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="support.title"
  description="support.description"
  sections={[
    {heading: 'support.people.heading', paragraphs: ['support.people.body']},
    {heading: 'support.legal.heading', paragraphs: ['support.legal.body']},
    {heading: 'support.public.heading', paragraphs: ['support.public.body']},
    {
      heading: 'support.security.heading',
      paragraphs: ['support.security.body'],
    },
  ]}
/>
