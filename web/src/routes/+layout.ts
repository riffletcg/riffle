import {loadCatalogue, loadCoreCatalogue, Messages} from '#lib/i18n.ts';
import type {LayoutLoad} from './$types';

export const load: LayoutLoad = async ({data}) => {
  const [catalogue, core] = await Promise.all([
    loadCatalogue(data.locale),
    loadCoreCatalogue(data.locale),
  ]);
  return {messages: new Messages(data.locale, catalogue, core)};
};
