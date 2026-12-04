import type {Messages} from '#lib/i18n.ts';

declare global {
  namespace App {
    interface Locals {
      /** The language this request is answered in. */
      locale: string;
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
