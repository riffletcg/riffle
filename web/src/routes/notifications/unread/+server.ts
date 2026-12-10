import {json} from '@sveltejs/kit';
import {ask, type Page} from '#lib/server/service.ts';
import {pageQuery} from '../../report/moderated.ts';
import type {Notice} from '../notices.ts';
import type {RequestHandler} from './$types';

// The service's session cookie. A browser without it is signed out, and the
// service is not asked.
const session = '__Host-riffle_session';

// The newest notices counted; past this many the count says "more than".
const counted = 100;

/**
 * Answers how many of the reader's newest notices are unread, for the count
 * every page shows beside the header, and whether the reader is signed in.
 */
export const GET: RequestHandler = async event => {
  const headers = {'Cache-Control': 'no-store'};
  const cookies = event.request.headers.get('cookie') ?? '';
  if (!cookies.includes(`${session}=`)) {
    return json({signedIn: false}, {headers});
  }
  const answer = await ask<Page<Notice>>(
    event,
    pageQuery(null, {page_size: String(counted)}),
    {area: 'notifications'},
  );
  if ('problem' in answer) {
    return json({signedIn: false}, {headers});
  }
  const unread = answer.data.items.filter(notice => !notice.read_at).length;
  return json(
    {
      signedIn: true,
      unread,
      more: unread === counted && Boolean(answer.data.next_page_token),
    },
    {headers},
  );
};
