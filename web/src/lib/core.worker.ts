/**
 * The shared core in a dedicated worker, which is where the browser lends the
 * core storage that outlasts the page, so a signed-in browser's local
 * database survives a reload.
 */
import {callCore} from './core.ts';
import {answerCalls} from './worker.ts';

answerCalls(callCore);
