/**
 * Passkeys in the browser.
 *
 * A ceremony is two requests to the service with the browser's own passkey
 * prompt between them. Nothing of the protocol is decided here: the service's
 * options go to the browser as they came, and the browser's answer goes back
 * as it came.
 */
import {failed, readProblem, type Problem} from './problems.ts';

type Ceremony = 'authentication' | 'registration';
type Options = PublicKeyCredentialCreationOptionsJSON &
  PublicKeyCredentialRequestOptionsJSON;
type Descriptor = PublicKeyCredentialDescriptorJSON;

// The prompt was closed or ran out of time, which only the browser knows.
const cancelled: Problem = {code: 'site.passkey_cancelled', params: {}};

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

function text(bytes: ArrayBuffer): string {
  return btoa(String.fromCharCode(...new Uint8Array(bytes)))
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
