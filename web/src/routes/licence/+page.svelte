<script lang="ts">
  import Message from '#lib/components/Message.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Document from '#lib/components/Document.svelte';
  import {site} from '#lib/site.ts';
</script>

<Document
  title="licence.title"
  description="licence.description"
  sections={[
    {heading: 'licence.source.heading', paragraphs: ['licence.source.body']},
    {heading: 'licence.others.heading', paragraphs: ['licence.others.body']},
  ]}
  values={{version: site.version, tag: site.tag}}
>
  <Callout icon="code">
    <p><Message id="licence.licence" /></p>
    <p><Message id="licence.service" /></p>
    <p><Message id="licence.warranty" /></p>
  </Callout>
</Document>
