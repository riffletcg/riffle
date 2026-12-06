<script lang="ts">
  import Document from '#lib/components/Document.svelte';
  import {site} from '#lib/site.ts';
</script>

<Document
  title="licence.title"
  description="licence.description"
  lead={['licence.licence', 'licence.service', 'licence.warranty']}
  sections={[
    {heading: 'licence.source.heading', paragraphs: ['licence.source.body']},
    {heading: 'licence.others.heading', paragraphs: ['licence.others.body']},
  ]}
  values={{version: site.version, tag: site.tag}}
/>
