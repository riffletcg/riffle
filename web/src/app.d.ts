import type {Messages} from '#lib/i18n.ts';
import type {Problem} from '#lib/problems.ts';

declare global {
  namespace App {
    interface Error {
      /** The short reference an unexpected error was logged with, for a reader to quote. */
      reference?: string;
      /** Why the service refused what the page asked of it, when it did. */
      problem?: Problem;
    }
    interface Locals {
      /** The language this request is answered in. */
      locale: string;
      /** Set when the page shows what someone asked search engines not to list. */
      unlisted?: boolean;
    }
    interface PageData {
      messages: Messages;
      /** A page shown by itself, as a broadcast tool shows it, without the site's header and navigation. */
      bare?: boolean;
    }
    interface PageState {
      /** A list handed from the list editor to the playtest page, and its game. */
      list?: string;
      game?: string;
    }
  }
}

export {};
