<script lang="ts">
  import Message from '#lib/components/Message.svelte';
  import Callout from '#lib/components/Callout.svelte';
  import Document from '#lib/components/Document.svelte';
  import Draft from '../Draft.svelte';
</script>

<Document
  title="privacy.title"
  description="privacy.description"
  updated="2026-12-08"
  sections={[
    {
      heading: 'privacy.who.heading',
      paragraphs: ['privacy.who.body', 'privacy.who.contacts'],
    },
    {heading: 'privacy.reading.heading', paragraphs: ['privacy.reading.body']},
    {
      heading: 'privacy.account.heading',
      paragraphs: [
        'privacy.account.body',
        'privacy.account.sessions',
        'privacy.account.cookies',
        'privacy.account.encrypted',
      ],
    },
    {heading: 'privacy.stored.heading', paragraphs: ['privacy.stored.body']},
    {
      heading: 'privacy.sharing.heading',
      paragraphs: ['privacy.sharing.intro'],
      items: [
        'privacy.sharing.statistics',
        'privacy.sharing.links',
        'privacy.sharing.events',
        'privacy.sharing.apps',
        'privacy.sharing.public',
        'privacy.sharing.trades',
      ],
    },
    {
      heading: 'privacy.overlays.heading',
      paragraphs: ['privacy.overlays.body'],
    },
    {
      heading: 'privacy.notifications.heading',
      paragraphs: ['privacy.notifications.body', 'privacy.notifications.push'],
    },
    {
      heading: 'privacy.host.heading',
      paragraphs: ['privacy.host.body', 'privacy.host.logs'],
    },
    {
      heading: 'privacy.transfers.heading',
      paragraphs: ['privacy.transfers.body'],
    },
    {heading: 'privacy.others.heading', paragraphs: ['privacy.others.body']},
    {
      heading: 'privacy.bases.heading',
      paragraphs: ['privacy.bases.intro'],
      items: [
        'privacy.bases.account',
        'privacy.bases.security',
        'privacy.bases.requests',
        'privacy.bases.moderation',
        'privacy.bases.statistics',
        'privacy.bases.handles',
      ],
    },
    {
      heading: 'privacy.rights.heading',
      paragraphs: ['privacy.rights.body', 'privacy.rights.more'],
    },
    {heading: 'privacy.links.heading', paragraphs: ['privacy.links.body']},
    {
      heading: 'privacy.california.heading',
      paragraphs: ['privacy.california.body'],
    },
    {heading: 'privacy.changes.heading', paragraphs: ['privacy.changes.body']},
  ]}
>
  <Draft />
  <Callout tone="good" icon="promises">
    <p><Message id="privacy.summary" /></p>
    <p><Message id="privacy.account" /></p>
  </Callout>
</Document>
