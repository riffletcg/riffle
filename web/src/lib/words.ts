import {page} from '$app/state';
import type {MessageKey, Values} from './i18n.ts';

/** Returns one of the site's messages in the language of the page being shown. */
export function t(key: MessageKey, values?: Values): string {
  return page.data.messages.text(key, values);
}

/** Returns the core's words for a code its result carried. */
export function coreText(
  code: string,
  params?: Record<string, unknown>,
): string {
  return page.data.messages.core(code, params);
}

/** Returns a value as a reader sees it: unknown when it is missing, none when a list is empty. */
export function shown(value: unknown): string {
  if (value === null || value === undefined || value === '') {
    return t('value.unknown');
  }
  if (Array.isArray(value)) {
    return value.length ? value.join(', ') : t('value.none');
  }
  return String(value);
}
