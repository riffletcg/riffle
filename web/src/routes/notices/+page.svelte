<script lang="ts">
  import Document from '#lib/components/Document.svelte';
  import Draft from '../Draft.svelte';
</script>

<Document
  title="notices.title"
  description="notices.description"
  lead={['notices.intro']}
  sections={[
    {
      heading: 'notices.wizards.heading',
      paragraphs: ['notice.wizards', 'notices.wizards.policy'],
    },
    {heading: 'notices.lss.heading', paragraphs: ['notices.lss.body']},
    {
      heading: 'notices.others.heading',
      paragraphs: ['notices.others.endorsement', 'notices.others.trademarks'],
    },
    {heading: 'notices.rights.heading', paragraphs: ['notices.rights.body']},
  ]}
>
  <Draft />
</Document>
