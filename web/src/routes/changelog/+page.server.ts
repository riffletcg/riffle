import service from '../../../../service/CHANGELOG.md?raw';
import website from '../../../CHANGELOG.md?raw';
import {readChangelog} from './changelog.ts';

// The files are built into the site, so they are read once, when the server starts.
const site = readChangelog(website);
const api = readChangelog(service);

/** The website's changelog and the API's, as the version being served was built with them. */
export function load() {
  return {site, api};
}
