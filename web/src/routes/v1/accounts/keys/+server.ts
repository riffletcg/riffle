import {relay} from '#lib/server/service.ts';
import type {RequestHandler} from './$types';

/** The account's wrapped keys, which a device reads to unlock and stores once when it makes them. */
export const GET: RequestHandler = event => relay(event, '/keys', 'accounts');
export const PUT: RequestHandler = event => relay(event, '/keys', 'accounts');
