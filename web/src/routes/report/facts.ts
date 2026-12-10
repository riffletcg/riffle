/** What a copyright notice says, in the reader's words, for the pages that show one. */
import {t} from '#lib/words.ts';
import {kindWords, type AuthorTakedown} from './moderated.ts';

/** What a notice says, as its author and staff both read it. */
export function noticeFacts(notice: AuthorTakedown) {
  const at = (when: string) => t('notice.at', {at: new Date(when)});
  return [
    {term: t('notice.number'), value: notice.takedown_id, code: true},
    {term: t('notice.about'), value: t(kindWords(notice.kind))},
    {term: t('notice.claimant'), value: notice.claimant_name},
    {term: t('copyright.work'), value: notice.work},
    {term: t('notice.received'), value: at(notice.received_at)},
    ...(notice.countered_at
      ? [{term: t('notice.countered'), value: at(notice.countered_at)}]
      : []),
    ...(notice.restore_after
      ? [{term: t('notice.restore'), value: at(notice.restore_after)}]
      : []),
  ];
}
