import type {Handle, HandleServerError} from '@sveltejs/kit/hooks';
import {version} from '$app/env';
import {PSEUDO_LOCALES} from '$app/env/private';
import {isUnlisted, staticHeaders} from '#lib/headers.ts';
import {direction, locales, pseudoLocales, resolveLocale} from '#lib/i18n.ts';
import {errorReference} from '#lib/problems.ts';
import {cachedPage} from '#lib/server/pages.ts';

/**
 * Chooses the request's language, answers from the cache at the edge where
 * it can, and sets the site's headers on what it renders.
 */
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

  return cachedPage(event, {locale, build: version}, async () => {
    const response = await resolve(event, {
      transformPageChunk: ({html}) =>
        html.replace('%lang%', locale).replace('%dir%', direction(locale)),
      // Of the typeface's files, only the Latin one is needed at once.
      preload: ({type, path}) =>
        type === 'js' ||
        type === 'css' ||
        (type === 'font' && path.includes('-latin-wght-normal')),
    });
    // A cache keeps one copy of a page for each language readers ask for.
    response.headers.append('Vary', 'Accept-Language');
    // A 304 refreshes the headers of the copy the browser holds, so it carries
    // none that would replace the page's own policy.
    if (response.status === 304) {
      return response;
    }
    // A page arrives with its own policy, which carries the hash of its script.
    for (const [name, value] of Object.entries(staticHeaders())) {
      if (!response.headers.has(name)) {
        response.headers.set(name, value);
      }
    }
    if (isUnlisted(event.url.pathname) || event.locals.unlisted) {
      response.headers.set('X-Robots-Tag', 'noindex');
    }
    return response;
  });
};

/**
 * Logs an error the site did not expect, or a failure of its own, with a
 * short reference the error page shows, so a reader can quote it. The log
 * names the route, never the address, which may hold a token.
 */
export const handleError: HandleServerError = ({kind, error, event}) => {
  const status = kind === 'unknown' ? 500 : error.status;
  if (kind !== 'unknown' && status < 500) {
    return;
  }
  const reference = errorReference();
  console.error(
    JSON.stringify({
      reference,
      status,
      method: event.request.method,
      route: event.route.id,
      error:
        kind !== 'unknown'
          ? error.message
          : error instanceof Error
            ? error.stack
            : String(error),
    }),
  );
  return {reference};
};
