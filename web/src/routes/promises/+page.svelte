<script lang="ts">
  import Document from '#lib/components/Document.svelte';
</script>

<Document
  title="promises.title"
  description="promises.description"
  lead={['promises.intro']}
  sections={[
    {heading: 'promises.free.heading', paragraphs: ['promises.free.body']},
    {
      heading: 'promises.reading.heading',
      paragraphs: ['promises.reading.body'],
    },
    {
      heading: 'promises.tracking.heading',
      paragraphs: ['promises.tracking.body'],
    },
    {heading: 'promises.open.heading', paragraphs: ['promises.open.body']},
    {heading: 'promises.rights.heading', paragraphs: ['promises.rights.body']},
    {heading: 'promises.costs.heading', paragraphs: ['promises.costs.body']},
    {heading: 'promises.end.heading', paragraphs: ['promises.end.body']},
    {
      heading: 'promises.requests.heading',
      paragraphs: ['promises.requests.body', 'promises.requests.today'],
    },
  ]}
/>
