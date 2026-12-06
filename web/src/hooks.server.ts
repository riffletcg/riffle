import type {Handle} from '@sveltejs/kit/hooks';
import {PSEUDO_LOCALES} from '$app/env/private';
import {staticHeaders} from '#lib/headers.ts';
import {direction, locales, pseudoLocales, resolveLocale} from '#lib/i18n.ts';

/** Chooses the request's language, and sets the site's headers on the answer. */
export const handle: Handle = async ({event, resolve}) => {
  // The made-up test languages are offered only where the Worker is told to.
  const offered = PSEUDO_LOCALES
    ? [...locales, ...Object.values(pseudoLocales)]
    : locales;
  const locale = resolveLocale(
    event.request.headers.get('accept-language'),
    offered,
  );
  event.locals.locale = locale;

  const response = await resolve(event, {
    transformPageChunk: ({html}) =>
      html.replace('%lang%', locale).replace('%dir%', direction(locale)),
  });
  // A cache keeps one copy of a page for each language readers ask for.
  response.headers.append('Vary', 'Accept-Language');
  // A page arrives with its own policy, which carries the nonce of its script.
  for (const [name, value] of Object.entries(staticHeaders())) {
    if (!response.headers.has(name)) {
      response.headers.set(name, value);
    }
  }
  return response;
};
