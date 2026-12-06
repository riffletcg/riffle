import {savingPage} from '#lib/server/account.ts';
import type {PageServerLoadEvent} from './$types';

export async function load(event: PageServerLoadEvent) {
  return savingPage(event);
}
