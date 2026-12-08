import {namesOf} from '#lib/server/people.ts';
import type {Page} from '#lib/server/service.ts';
import {pageQuery, targetOf, type ReportView} from '../../report/moderated.ts';
import {staffRead} from '../staff.ts';
import type {PageServerLoadEvent} from './$types';

/** Reads the reports on one thing, with the names of who reported it and who wrote it. */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const target = targetOf(event.url.searchParams);
  if (!target) {
    return {target: undefined};
  }
  const query = pageQuery(event.url.searchParams.get('page'), {
    kind: target.kind,
    target_id: target.id,
  });
  const reports = await staffRead<Page<ReportView>>(
    event,
    `/staff/reports${query}`,
  );
  if (!reports) {
    return {target, passkey: true as const};
  }
  return {
    target,
    reports: reports.items,
    next: reports.next_page_token ?? undefined,
    names: await namesOf(
      event,
      reports.items.flatMap(report => [report.reporter_id, report.author_id]),
    ),
  };
}
