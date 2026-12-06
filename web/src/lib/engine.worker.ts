/**
 * The rules engine in a dedicated worker, so a game's step or an experiment
 * of thousands of games runs while the page stays responsive.
 */
import {callEngine} from './engine.ts';
import {answerCalls} from './worker.ts';

answerCalls(callEngine);
