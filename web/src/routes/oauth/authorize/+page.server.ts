import {fail, redirect} from '@sveltejs/kit';
import type {Problem} from '#lib/problems.ts';
import {ask, signedOut, type Caller} from '#lib/server/service.ts';
import {wordsVersion, type Authorization} from '#lib/server/account.ts';
import {reachOf, resourceName} from '#lib/sharing.ts';
import type {Actions, PageServerLoadEvent} from './$types';

// The words a person agrees to when they allow an app, which the grant is kept with.
const agreedWords = ['oauth.explain', 'oauth.readable.explain'] as const;

/** The service's path for the app's request, as the app put it in this page's address. */
const requestPath = (url: URL) => `/oauth/authorization${url.search}`;

/**
 * Where to send the browser back to the app, when the service refused the
 * request for a fault the app should hear of.
 */
function backToApp(problem: Problem) {
  const to = problem.params.redirect_to;
  return problem.code === 'accounts.oauth_request_refused' &&
    typeof to === 'string'
    ? to
    : undefined;
}

/**
 * Reads an app's request to act for the signed-in account, as the page shows
 * it. A request whose app or address the service does not know is refused
 * here and sends nobody anywhere; any other fault goes back to the app.
 */
export async function load(event: PageServerLoadEvent) {
  event.setHeaders({'Cache-Control': 'no-store'});
  const {url} = event;
  const here = `${url.pathname}${url.search}`;
  const answer = await ask<Authorization>(event, requestPath(url));
  if (signedOut(answer)) {
    return {here, asked: undefined};
  }
  if ('problem' in answer) {
    const back = backToApp(answer.problem);
    if (back) {
      // The app's own address, which the service built from the ones it registered.
      redirect(303, back, {external: true});
    }
    return {here, asked: undefined, refused: answer.problem};
  }
  const {client, redirect_uri, resource, scopes, granted} = answer.data;
  return {
    here,
    asked: {
      app: client.name ?? undefined,
      uri: client.uri ?? undefined,
      verified: client.verified,
      client: client.client_id,
      returnsTo: new URL(redirect_uri).host,
      resource: resourceName(resource),
      reaches: reachOf(scopes.map(scope => scope.scope)),
      readable: [...new Set(scopes.flatMap(scope => scope.readable))],
      granted,
    },
  };
}

/** Sends the service the person's answer, and says where the app is waiting for it. */
async function decide(caller: Caller & {url: URL}, approved: boolean) {
  const answer = await ask<{redirect_to: string}>(
    caller,
    '/oauth/authorization',
    {
      method: 'POST',
      body: {
        ...Object.fromEntries(caller.url.searchParams),
        approved,
        text_version: await wordsVersion(agreedWords),
      },
    },
  );
  if ('problem' in answer) {
    const back = backToApp(answer.problem);
    return back
      ? {returnTo: back}
      : fail(answer.status, {problem: answer.problem});
  }
  return {returnTo: answer.data.redirect_to};
}

export const actions = {
  /** Allows the app, or refuses it, as the button pressed says. */
  default: async event => {
    const approved = (await event.request.formData()).get('approved');
    return decide(event, approved === 'true');
  },
} satisfies Actions;
