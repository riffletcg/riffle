<script lang="ts">
  import Message from '#lib/components/Message.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Document from '#lib/components/Document.svelte';
  import Draft from '../Draft.svelte';

  // The day a person last went through the whole site by hand, as
  // `YYYY-MM-DD`, set after each such check. None has been made yet.
  const checked: string | undefined = undefined;
</script>

<Document
  title="accessibility.title"
  description="accessibility.description"
  updated="2026-12-08"
  values={checked ? {checked: new Date(checked)} : undefined}
  sections={[
    {
      heading: 'accessibility.how.heading',
      paragraphs: [
        'accessibility.how.body',
        ...(checked ? (['accessibility.how.checked'] as const) : []),
      ],
    },
    {
      heading: 'accessibility.now.heading',
      paragraphs: [
        'accessibility.now.keyboard',
        'accessibility.now.scripts',
        'accessibility.now.needsScripts',
        'accessibility.now.theme',
      ],
    },
    {
      heading: 'accessibility.report.heading',
      paragraphs: ['accessibility.report.body'],
    },
  ]}
>
  <Draft />
  <Callout tone="info" icon="check">
    <p><Message id="accessibility.standard" /></p>
  </Callout>
</Document>
