import {existsSync, readFileSync} from 'node:fs';
import {describe, expect, it} from 'vitest';
import {links, site} from '#lib/site.ts';

describe('the security contact file', () => {
  const fields = new Map(
    readFileSync('static/.well-known/security.txt', 'utf8')
      .trim()
      .split('\n')
      .map(line => {
        const separator = line.indexOf(': ');
        return [line.slice(0, separator), line.slice(separator + 2)];
      }),
  );

  it('says where to report a vulnerability', () => {
    expect(fields.get('Contact')).toBe(
      `${links.repository}/security/advisories/new`,
    );
  });

  it('expires in the future, and less than a year from now', () => {
    const expires = Date.parse(fields.get('Expires')!);
    const year = 365 * 24 * 60 * 60 * 1000;
    expect(expires).toBeGreaterThan(Date.now());
    expect(expires).toBeLessThan(Date.now() + year);
  });

  it('names its own address', () => {
    expect(fields.get('Canonical')).toBe(
      `${site.origin}/.well-known/security.txt`,
    );
  });
});

describe('the page template', () => {
  const template = readFileSync('src/app.html', 'utf8');
  const files = [...template.matchAll(/%sveltekit\.assets%\/([\w.-]+)/g)].map(
    match => match[1],
  );

  it.each([...files, 'link-preview.png'])('links to %s, which exists', file => {
    expect(existsSync(`static/${file}`)).toBe(true);
  });
});
