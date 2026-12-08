/**
 * Passkeys in the browser.
 *
 * A ceremony is two requests to the service with the browser's own passkey
 * prompt between them. Nothing of the protocol is decided here: the service's
 * options go to the browser as they came, and the browser's answer goes back
 * as it came.
 *
 * A passkey that can derive a secret, through the WebAuthn PRF extension, also
 * opens the account's master key on a new device. That secret never leaves
 * the device: asking for it is a prompt of the browser's own, with no request
 * to the service.
 */
import {askCore} from './core.ts';
import {failed, readProblem, type Problem} from './problems.ts';

type Ceremony = 'authentication' | 'registration';
type Options = PublicKeyCredentialCreationOptionsJSON &
  PublicKeyCredentialRequestOptionsJSON;
type Descriptor = PublicKeyCredentialDescriptorJSON;

// The prompt was closed or ran out of time, which only the browser knows.
const cancelled: Problem = {code: 'site.passkey_cancelled', params: {}};

// The passkey signed, but its device or browser derives no secret from it.
const secretless: Problem = {code: 'site.passkey_no_prf', params: {}};

/** Says whether this browser can use a passkey at all. */
export function passkeysWork(): boolean {
  return (
    typeof PublicKeyCredential === 'function' && 'credentials' in navigator
  );
}

function bytes(text: string): ArrayBuffer {
  const base64 = text.replaceAll('-', '+').replaceAll('_', '/');
  return Uint8Array.from(atob(base64), character => character.charCodeAt(0))
    .buffer;
}

function text(bytes: BufferSource): string {
  const view = ArrayBuffer.isView(bytes)
    ? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength)
    : new Uint8Array(bytes);
  return btoa(String.fromCharCode(...view))
    .replaceAll('+', '-')
    .replaceAll('/', '_')
    .replaceAll('=', '');
}

const identified = (credentials: Descriptor[]) =>
  credentials.map(credential => ({...credential, id: bytes(credential.id)}));

/**
 * Turns the options' base64url fields into bytes, for a browser that cannot
 * read the options as JSON itself.
 */
function binary(options: Partial<Options>) {
  const {challenge, user, allowCredentials, excludeCredentials} = options;
  return {
    ...options,
    challenge: bytes(challenge!),
    ...(user && {user: {...user, id: bytes(user.id)}}),
    ...(allowCredentials && {allowCredentials: identified(allowCredentials)}),
    ...(excludeCredentials && {
      excludeCredentials: identified(excludeCredentials),
    }),
  };
}

/**
 * Writes a credential as JSON, for a browser that cannot do so itself: every
 * field of bytes becomes base64url text.
 */
function written(credential: PublicKeyCredential) {
  const response: Record<string, unknown> = {};
  const answer = credential.response as unknown as Record<string, unknown> &
    Partial<AuthenticatorAttestationResponse>;
  for (const name of [
    'clientDataJSON',
    'attestationObject',
    'authenticatorData',
    'signature',
    'userHandle',
  ]) {
    const field = answer[name];
    if (field instanceof ArrayBuffer) {
      response[name] = text(field);
    }
  }
  if (answer.getTransports) {
    response.transports = answer.getTransports();
  }
  return {
    id: credential.id,
    rawId: text(credential.rawId),
    type: credential.type,
    response,
    clientExtensionResults: credential.getClientExtensionResults(),
  };
}

// The browser's prompt for each ceremony, and its own reader of the options
// where it has one.
const prompts = {
  authentication: (options: Options) =>
    navigator.credentials.get({
      publicKey:
        'parseRequestOptionsFromJSON' in PublicKeyCredential
          ? PublicKeyCredential.parseRequestOptionsFromJSON(options)
          : (binary(options) as PublicKeyCredentialRequestOptions),
    }),
  // The service's options ask for `prf`, since some passkeys derive a secret only if asked when made.
  registration: (options: Options) =>
    navigator.credentials.create({
      publicKey:
        'parseCreationOptionsFromJSON' in PublicKeyCredential
          ? PublicKeyCredential.parseCreationOptionsFromJSON(options)
          : (binary(options) as PublicKeyCredentialCreationOptions),
    }),
};

function send(ceremony: Ceremony, step: 'start' | 'finish', body?: unknown) {
  return fetch(`/v1/accounts/passkeys/${ceremony}/${step}`, {
    method: 'POST',
    headers: {
      Accept: 'application/json, application/problem+json',
      ...(body ? {'Content-Type': 'application/json'} : {}),
    },
    body: body ? JSON.stringify(body) : undefined,
  });
}

/** Runs one ceremony, and returns why it stopped if it did not finish. */
async function perform(
  ceremony: Ceremony,
  details?: {name: string},
): Promise<Problem | undefined> {
  try {
    const started = await send(ceremony, 'start');
    if (!started.ok) {
      return await readProblem(started);
    }
    const {ceremony: name, options} = await started.json();
    const credential = (await prompts[ceremony](options.publicKey).catch(
      () => null,
    )) as PublicKeyCredential | null;
    if (!credential) {
      return cancelled;
    }
    const finished = await send(ceremony, 'finish', {
      ...details,
      ceremony: name,
      credential:
        'toJSON' in credential ? credential.toJSON() : written(credential),
    });
    return finished.ok ? undefined : await readProblem(finished);
  } catch {
    return failed;
  }
}

/** Signs the browser in with a passkey the person chooses. */
export const signInWithPasskey = () => perform('authentication');

/** Adds a passkey to the signed-in account, under a name. */
export const addPasskey = (name: string) => perform('registration', {name});

/**
 * Asks for the secret one of the named passkeys derives, which opens the
 * master key on this device. The person chooses the passkey; the service is
 * asked nothing, and the challenge is this browser's own, since nothing here
 * is a sign-in.
 */
export async function passkeySecret(
  credentials: string[],
): Promise<{credential: string; secret: string} | {problem: Problem}> {
  try {
    // What every client asks a passkey's PRF for, the core's one input, so
    // that one passkey gives the same secret in the website and in each app.
    const prfInput = new TextEncoder().encode(await askCore('prf_input'));
    const credential = (await navigator.credentials
      .get({
        publicKey: {
          challenge: crypto.getRandomValues(new Uint8Array(32)),
          allowCredentials: credentials.map(id => ({
            type: 'public-key' as const,
            id: bytes(id),
          })),
          userVerification: 'required',
          extensions: {prf: {eval: {first: prfInput}}},
        },
      })
      .catch(() => null)) as PublicKeyCredential | null;
    if (!credential) {
      return {problem: cancelled};
    }
    const secret = credential.getClientExtensionResults().prf?.results?.first;
    return secret
      ? {credential: credential.id, secret: text(secret)}
      : {problem: secretless};
  } catch {
    return {problem: failed};
  }
}
