<script lang="ts">
  import Document, {type Section} from '#lib/components/Document.svelte';
  import Draft from '../Draft.svelte';

  // The US state whose law governs these terms, beside federal law: where
  // Riffle's owner lives, which he names here. Until he does, the terms leave
  // the governing-law section out.
  const state: string | undefined = undefined;

  const law: Section[] = state
    ? [{heading: 'terms.law.heading', paragraphs: ['terms.law.body']}]
    : [];
</script>

<Document
  title="terms.title"
  description="terms.description"
  updated="2026-12-08"
  values={{state: state ?? ''}}
  sections={[
    {heading: 'terms.use.heading', paragraphs: ['terms.use.body']},
    {heading: 'terms.account.heading', paragraphs: ['terms.account.body']},
    {heading: 'terms.content.heading', paragraphs: ['terms.content.body']},
    {heading: 'terms.code.heading', paragraphs: ['terms.code.body']},
    {heading: 'terms.property.heading', paragraphs: ['terms.property.body']},
    {heading: 'terms.warranty.heading', paragraphs: ['terms.warranty.body']},
    {heading: 'terms.liability.heading', paragraphs: ['terms.liability.body']},
    ...law,
    {heading: 'terms.changes.heading', paragraphs: ['terms.changes.body']},
  ]}
>
  <Draft />
</Document>
