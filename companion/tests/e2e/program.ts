/**
 * The pages with a stand-in for the program behind them.
 *
 * The stand-in answers the pages' questions with what the library gives for a
 * made-up session, which its own tests write under `tests/fixtures/`.
 */
import {readFileSync} from 'node:fs';
import {test as base, expect, type Page} from '@playwright/test';
import type {Guess, Overlay, View} from '../../ui/src/lib/types.ts';

export {expect};

function fixture<T>(name: string): T {
  const file = new URL(`../fixtures/${name}.json`, import.meta.url);
  return JSON.parse(readFileSync(file, 'utf8')) as T;
}

export const view = () => fixture<View>('view');
export const overlay = () => fixture<Overlay>('overlay');
export const guess = () => fixture<Guess>('guess');

/** What the program answers each question the pages ask it. */
export interface Answers {
  view?: View;
  overlay?: Overlay;
  guess?: Guess | null;
}

/** What the pages asked the program to do, in order. */
export type Asked = {command: string; values: Record<string, unknown>}[];

/**
 * What a page did that it never may: an address it asked for, an error, or a
 * file it saved itself instead of handing it to the program.
 */
export interface Strays {
  requests: string[];
  errors: string[];
  downloads: string[];
}

export class Program {
  readonly strays: Strays = {requests: [], errors: [], downloads: []};

  constructor(readonly page: Page) {
    const own = new URL(test.info().project.use.baseURL!).origin;
    page.on('request', request => {
      if (new URL(request.url()).origin !== own) {
        this.strays.requests.push(request.url());
      }
    });
    page.on('pageerror', error => this.strays.errors.push(error.message));
    page.on('download', file =>
      this.strays.downloads.push(file.suggestedFilename()),
    );
    page.on('console', message => {
      if (message.type() === 'error') this.strays.errors.push(message.text());
    });
  }

  /** Opens a page with the program answering as given. */
  async open(path: string, answers: Answers) {
    await this.page.addInitScript(given => {
      const asked: {command: string; values: unknown}[] = [];
      const listeners: ((event: {payload: null}) => void)[] = [];
      const program = {
        asked,
        /** Says, as the program does, that what the pages show may have changed. */
        changed: () => listeners.forEach(tell => tell({payload: null})),
      };
      Object.assign(window, {
        program,
        __TAURI_EVENT_PLUGIN_INTERNALS__: {unregisterListener() {}},
        __TAURI_INTERNALS__: {
          transformCallback: (tell: (event: {payload: null}) => void) =>
            listeners.push(tell),
          invoke: async (command: string, values: unknown) => {
            const reads = ['view', 'overlay', 'guess'];
            if (!reads.includes(command) && !command.startsWith('plugin:')) {
              asked.push({command, values});
            }
            return given[command as keyof typeof given] ?? null;
          },
        },
      });
    }, answers);
    await this.page.goto(path);
  }

  asked(): Promise<Asked> {
    return this.page.evaluate(
      () => (window as unknown as {program: {asked: Asked}}).program.asked,
    );
  }
}

export const test = base.extend<{program: Program}>({
  program: async ({page}, use) => {
    const program = new Program(page);
    await use(program);
    // Whatever a test looked at, the page asked for nothing outside its own
    // files, broke no rule of its policy, and saved no file itself.
    expect(program.strays).toEqual({requests: [], errors: [], downloads: []});
  },
});
