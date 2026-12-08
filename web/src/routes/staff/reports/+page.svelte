<script lang="ts">
  import {resolve} from '$app/paths';
  import Badge from '#lib/components/Badge.svelte';
  import EmptyState from '#lib/components/EmptyState.svelte';
  import Head from '#lib/components/Head.svelte';
  import PageHeader from '#lib/components/PageHeader.svelte';
  import Panel from '#lib/components/Panel.svelte';
  import {person} from '#lib/people.ts';
  import {t} from '#lib/words.ts';
  import {kinds, reasons} from '../../report/moderated.ts';
  import Passkey from '../Passkey.svelte';
  import type {PageProps} from './$types';

  const {data}: PageProps = $props();

  const who = (id: string | null | undefined) =>
    person(id, '', data.names ?? {});

  /** A reason's words; one the site has no words for is shown as the service names it. */
  const reasonWords = (reason: string) =>
    reason in reasons ? t(reasons[reason as keyof typeof reasons]) : reason;
</script>

<Head
  title={t('layout.title', {page: t('staff.reportsTitle')})}
  description={t('staff.reportsDescription')}
  indexed={false}
/>

<PageHeader
  eyebrow={t('staff.title')}
  title={t('staff.reportsTitle')}
  subtitle={data.target
    ? t('staff.reportsOn', {thing: t(kinds[data.target.kind])})
    : undefined}
>
  {#snippet actions()}
    <a class="button quiet" href={resolve('/staff')}>{t('staff.back')}</a>
  {/snippet}
</PageHeader>

{#if !data.target}
  <EmptyState title={t('report.nothing')} icon="alert" level={2} />
{:else if 'passkey' in data}
  <Passkey />
{:else}
  <Panel title={t('staff.reportsList')} id="reports" flush>
    {#if data.reports.length}
      <ul aria-labelledby="reports" class="rows">
        {#each data.reports as report (report.report_id)}
          <li>
            <div class="top">
              <h3>
                {t('staff.report', {
                  reporter: who(report.reporter_id),
                  reason: reasonWords(report.reason),
                  at: new Date(report.created_at),
                })}
              </h3>
              {#if report.upheld === true}
                <Badge tone="bad">{t('staff.upheld')}</Badge>
              {:else if report.upheld === false}
                <Badge tone="good">{t('staff.notUpheld')}</Badge>
              {/if}
            </div>
            <p class="small">
              {t('staff.weight', {
                weight: report.weight,
                author: who(report.author_id),
              })}
            </p>
            <blockquote><bdi>{report.text_reported}</bdi></blockquote>
          </li>
        {/each}
      </ul>
      {#if data.next}
        <p class="more">
          <a
            href={resolve(
              `/staff/reports?${new URLSearchParams({
                kind: data.target.kind,
                id: data.target.id,
                page: data.next,
              })}`,
            )}
          >
            {t('staff.more')}
          </a>
        </p>
      {/if}
    {:else}
      <div class="inside">
        <EmptyState title={t('staff.reportsEmpty')} icon="check" />
      </div>
    {/if}
  </Panel>
{/if}

<style>
  .rows {
    max-inline-size: none;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .rows > li {
    margin: 0;
    padding: var(--space-2);
  }

  .rows > li + li {
    border-block-start: 0.0625rem solid var(--color-line);
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-0-5) var(--space-2);
  }

  h3 {
    margin: 0;
    font-size: var(--size-text);
  }

  blockquote {
    margin: 0;
    padding-inline-start: var(--space-1-5);
    border-inline-start: 0.1875rem solid var(--color-tint-strong);
    white-space: pre-wrap;
  }

  .more,
  .inside {
    margin: 0;
    padding: var(--space-2);
  }
</style>
