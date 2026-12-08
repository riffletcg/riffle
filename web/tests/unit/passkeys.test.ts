import {afterEach, describe, expect, it, vi} from 'vitest';
import {
  addPasskey,
  passkeySecret,
  passkeysWork,
  signInWithPasskey,
} from '#lib/passkeys.ts';
import {failed} from '#lib/problems.ts';
import {refusal, serviceAnswering, site} from './browser.ts';

// The page asks its worker for the core's PRF input; here the core answers at once.
vi.mock('#lib/core.ts', async () => {
  const {core} = await import('../fixtures/core.ts');
  return {askCore: async () => core.prf_input()};
});

afterEach(() => {
  vi.unstubAllGlobals();
});

const bytes = (...values: number[]) => new Uint8Array(values).buffer;

// The bytes 251, 255, 254 are `-__-` in base64url and `+//+` in base64.
const challenge = '-__-';
const started = (publicKey: object) => ({
  json: {ceremony: 'rfc_c', options: {publicKey, mediation: 'conditional'}},
});

/** Puts a browser's passkey interface in place, and returns what it was asked. */
function browserWith(
  credential: object | Error,
  reader: Record<string, (options: object) => object> = {},
) {
  const asked: Array<{publicKey: object}> = [];
  const prompt = async (options: {publicKey: object}) => {
    asked.push(options);
    if (credential instanceof Error) {
      throw credential;
    }
    return credential;
  };
  vi.stubGlobal(
    'PublicKeyCredential',
    Object.assign(() => {}, reader),
  );
  vi.stubGlobal('navigator', {credentials: {get: prompt, create: prompt}});
  return asked;
}

describe('whether a browser can use passkeys', () => {
  it('is no without the passkey interface', () => {
    expect(passkeysWork()).toBe(false);
  });

  it('is yes with it', () => {
    browserWith({});
    expect(passkeysWork()).toBe(true);
  });
});

describe('signing in with a passkey', () => {
  const modern = {toJSON: () => ({id: 'c', written: 'by the browser'})};

  it('hands the service’s options to the browser’s own reader, and its answer to the service', async () => {
    const asked = browserWith(modern, {
      parseRequestOptionsFromJSON: options => ({read: options}),
    });
    const sent = serviceAnswering(started({challenge, rpId: 'localhost'}), {
      json: {},
    });

    expect(await signInWithPasskey()).toBeUndefined();
    expect(sent.map(request => [request.method, request.url])).toEqual([
      ['POST', `${site}/v1/accounts/passkeys/authentication/start`],
      ['POST', `${site}/v1/accounts/passkeys/authentication/finish`],
    ]);
    expect(sent[0].body).toBeNull();
    // Only the options for the passkey are passed on, so the prompt opens at once.
    expect(asked).toEqual([
      {publicKey: {read: {challenge, rpId: 'localhost'}}},
    ]);
    expect(await sent[1].json()).toEqual({
      ceremony: 'rfc_c',
      credential: {id: 'c', written: 'by the browser'},
    });
  });

  it('turns the options’ text into bytes itself in a browser that cannot', async () => {
    const asked = browserWith(modern);
    serviceAnswering(
      started({
        challenge,
        allowCredentials: [{type: 'public-key', id: 'AQID'}],
      }),
      {json: {}},
    );
    await signInWithPasskey();
    expect(asked[0].publicKey).toEqual({
      challenge: bytes(251, 255, 254),
      allowCredentials: [{type: 'public-key', id: bytes(1, 2, 3)}],
    });
  });

  it('writes the browser’s answer as text itself in a browser that cannot', async () => {
    browserWith({
      id: 'AQID',
      rawId: bytes(1, 2, 3),
      type: 'public-key',
      response: {
        clientDataJSON: bytes(251, 255, 254),
        authenticatorData: bytes(4),
        signature: bytes(5, 6),
        userHandle: null,
      },
      getClientExtensionResults: () => ({}),
    });
    const sent = serviceAnswering(started({challenge}), {json: {}});
    await signInWithPasskey();
    expect((await sent[1].json()).credential).toEqual({
      id: 'AQID',
      rawId: 'AQID',
      type: 'public-key',
      response: {
        clientDataJSON: '-__-',
        authenticatorData: 'BA',
        signature: 'BQY',
      },
      clientExtensionResults: {},
    });
  });

  it('says the prompt was closed, and sends the service nothing more', async () => {
    browserWith(
      new DOMException('The operation was aborted', 'NotAllowedError'),
    );
    const sent = serviceAnswering(started({challenge}));
    expect(await signInWithPasskey()).toEqual({
      code: 'site.passkey_cancelled',
      params: {},
    });
    expect(sent).toHaveLength(1);
  });

  it.each([
    ['starting', [refusal(429, 'request.rate_limited', {retry_after: 5})]],
    [
      'finishing',
      [
        started({challenge}),
        refusal(429, 'request.rate_limited', {retry_after: 5}),
      ],
    ],
  ])(
    'gives the service’s reason when %s is refused',
    async (_step, answers) => {
      browserWith(modern);
      serviceAnswering(...answers);
      expect(await signInWithPasskey()).toEqual({
        code: 'request.rate_limited',
        params: {retry_after: 5},
      });
    },
  );

  it('is a failure when the site cannot be reached', async () => {
    browserWith(modern);
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('offline')));
    expect(await signInWithPasskey()).toEqual(failed);
  });
});

describe('adding a passkey', () => {
  const made = {
    id: 'AQID',
    rawId: bytes(1, 2, 3),
    type: 'public-key',
    response: {
      clientDataJSON: bytes(7),
      attestationObject: bytes(8, 9),
      getTransports: () => ['internal'],
    },
    getClientExtensionResults: () => ({credProps: {rk: true}}),
  };
  const options = {
    challenge,
    rp: {name: 'Riffle', id: 'localhost'},
    user: {id: 'AQID', name: 'a@example.com', displayName: 'a@example.com'},
    excludeCredentials: [{type: 'public-key', id: 'BA'}],
    extensions: {prf: {}},
  };

  it('makes one with the service’s options, which ask that it derive secrets, and sends it under its name', async () => {
    const asked = browserWith(made);
    const sent = serviceAnswering(started(options), {status: 201, json: {}});

    expect(await addPasskey('Laptop')).toBeUndefined();
    expect(sent.map(request => request.url)).toEqual([
      `${site}/v1/accounts/passkeys/registration/start`,
      `${site}/v1/accounts/passkeys/registration/finish`,
    ]);
    expect(asked[0].publicKey).toEqual({
      ...options,
      challenge: bytes(251, 255, 254),
      user: {...options.user, id: bytes(1, 2, 3)},
      excludeCredentials: [{type: 'public-key', id: bytes(4)}],
    });
    expect(await sent[1].json()).toEqual({
      ceremony: 'rfc_c',
      name: 'Laptop',
      credential: {
        id: 'AQID',
        rawId: 'AQID',
        type: 'public-key',
        response: {
          clientDataJSON: 'Bw',
          attestationObject: 'CAk',
          transports: ['internal'],
        },
        clientExtensionResults: {credProps: {rk: true}},
      },
    });
  });

  it('uses the browser’s own reader of the options where it has one', async () => {
    const asked = browserWith(made, {
      parseCreationOptionsFromJSON: options => ({read: options}),
    });
    serviceAnswering(started(options), {status: 201, json: {}});
    await addPasskey('Laptop');
    expect(asked).toEqual([{publicKey: {read: options}}]);
  });

  it('says to sign in again when the sign-in is not recent', async () => {
    browserWith(made);
    serviceAnswering(refusal(403, 'request.reauthentication_required'));
    expect(await addPasskey('Laptop')).toEqual({
      code: 'request.reauthentication_required',
      params: {},
    });
  });
});

describe('asking a passkey for the secret that unlocks', () => {
  const holding = (results: object) => ({
    id: '-__-',
    getClientExtensionResults: () => results,
  });

  it('asks the browser alone, for the named passkeys and the same PRF input every client uses', async () => {
    const asked = browserWith(
      holding({prf: {results: {first: bytes(251, 255, 254)}}}),
    );
    const sent = serviceAnswering();
    expect(await passkeySecret(['-__-', 'AQ'])).toEqual({
      credential: '-__-',
      secret: '-__-',
    });
    expect(sent).toEqual([]);
    const {publicKey} = asked[0] as {
      publicKey: PublicKeyCredentialRequestOptions;
    };
    expect(
      publicKey.allowCredentials!.map(({id}) => [
        ...new Uint8Array(id as ArrayBuffer),
      ]),
    ).toEqual([[251, 255, 254], [1]]);
    expect(publicKey.userVerification).toBe('required');
    expect(
      new TextDecoder().decode(
        publicKey.extensions!.prf!.eval!.first as Uint8Array,
      ),
    ).toBe('riffle.kek.prf.v1');
  });

  it('says so when the passkey derives no secret', async () => {
    browserWith(holding({}));
    expect(await passkeySecret(['-__-'])).toEqual({
      problem: {code: 'site.passkey_no_prf', params: {}},
    });
  });

  it('says so when the prompt is closed', async () => {
    browserWith(new Error('NotAllowedError'));
    expect(await passkeySecret(['-__-'])).toEqual({
      problem: {code: 'site.passkey_cancelled', params: {}},
    });
  });
});
