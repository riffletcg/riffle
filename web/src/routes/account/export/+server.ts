import {redirect} from '@sveltejs/kit';
import {readProblem} from '#lib/problems.ts';
import {callService} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/**
 * Hands the browser everything the service holds about the account, as one
 * file to keep. A page's script asks for it as JSON and is given a refusal as
 * a problem document; a form sent without a script is sent back to the
 * account page, which shows the reason.
 */
export const POST: RequestHandler = async event => {
  const answer = await callService(event, '/export', {method: 'POST'});
  if (answer.ok) {
    const day = new Date().toISOString().slice(0, 10);
    return new Response(answer.body, {
      headers: {
        'Cache-Control': 'no-store',
        'Content-Type': 'application/json',
        'Content-Disposition': `attachment; filename="riffle-account-${day}.json"`,
      },
    });
  }
  if (event.request.headers.get('accept')?.includes('application/json')) {
    return new Response(answer.body, {
      status: answer.status,
      headers: {
        'Cache-Control': 'no-store',
        'Content-Type':
          answer.headers.get('content-type') ?? 'application/problem+json',
      },
    });
  }
  const {code} = await readProblem(answer);
  redirect(303, `/account?refused=${encodeURIComponent(code)}#data`);
};
