-- Delegated access: apps outside Riffle that a user lets act for them, under OAuth 2.1 with
-- PKCE (ADR 0037).
--
-- An app registers as a client. A user's grant names the app, the resource its tokens are
-- for, and the scopes the user agreed to. An authorization code carries one agreement to the
-- app's token request and works once. The app's tokens are then a session of the kind `app`,
-- so they are stored as digests, expire, and rotate the way a device's do.
--
-- A refresh token that has been traded away is kept as its digest for a while, so that
-- presenting it again is recognised as reuse and ends the session it belonged to (RFC 9700,
-- section 4.14.2). This holds for devices' sessions as much as for apps'.

-- Anyone may register an app, as RFC 7591 allows, so a client belongs to no account.
CREATE TABLE clients (
    client_id text PRIMARY KEY,
    -- The digest of a confidential client's secret. A public client, such as a native app,
    -- has none and proves itself by PKCE alone.
    secret_sha256 text,
    name text,
    uri text,
    -- Compared exactly, except for the port of a loopback address (RFC 8252, section 7.3).
    redirect_uris text[] NOT NULL CHECK (cardinality(redirect_uris) BETWEEN 1 AND 10),
    created_at timestamptz NOT NULL DEFAULT now()
);
SELECT kernel.shared('clients', 'SELECT, INSERT');

CREATE TABLE grants (
    grant_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    client_id text NOT NULL REFERENCES clients,
    -- The resource indicator (RFC 8707) every token of the grant is bound to.
    resource text NOT NULL,
    -- Every scope the user has agreed to give the app.
    scopes text[] NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz
);
CREATE UNIQUE INDEX grants_one_in_force ON grants (user_id, client_id, resource)
    WHERE revoked_at IS NULL;
SELECT kernel.owned_by_user('grants');

CREATE TABLE authorization_codes (
    code_sha256 text PRIMARY KEY,
    grant_id uuid NOT NULL REFERENCES grants ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users,
    -- The scopes agreed to this time, which the tokens the code is traded for carry.
    scopes text[] NOT NULL,
    -- The address as the app's request named it, which its token request must repeat; null
    -- when the request named none.
    redirect_uri text,
    code_challenge text NOT NULL,
    expires_at timestamptz NOT NULL,
    redeemed_at timestamptz,
    -- The session the code was traded for, which presenting the code again ends.
    session_id uuid
);
SELECT kernel.owned_by_user('authorization_codes');
CREATE POLICY presented ON authorization_codes FOR SELECT TO riffle_accounts
    USING (code_sha256 = kernel.presented());
CREATE POLICY expired ON authorization_codes TO riffle_accounts USING (expires_at < now());

ALTER TABLE sessions
    DROP CONSTRAINT sessions_kind_check,
    ADD CONSTRAINT sessions_kind_check CHECK (kind IN ('browser', 'device', 'app')),
    DROP CONSTRAINT sessions_method_check,
    ADD CONSTRAINT sessions_method_check CHECK (method IN ('passkey', 'email_link', 'grant')),
    -- An app's session belongs to a grant, which ending ends it.
    ADD COLUMN grant_id uuid REFERENCES grants ON DELETE CASCADE,
    -- The scopes an app's tokens carry: those agreed to in the request that began it.
    ADD COLUMN scopes text[],
    ADD CONSTRAINT an_app_holds_a_grant
        CHECK ((kind = 'app') = (grant_id IS NOT NULL AND scopes IS NOT NULL));
CREATE INDEX ON sessions (grant_id) WHERE grant_id IS NOT NULL;

CREATE TABLE retired_refresh_tokens (
    secret_sha256 text PRIMARY KEY,
    session_id uuid NOT NULL REFERENCES sessions ON DELETE CASCADE,
    user_id uuid NOT NULL REFERENCES users,
    retired_at timestamptz NOT NULL DEFAULT now()
);
SELECT kernel.owned_by_user('retired_refresh_tokens');
CREATE POLICY presented ON retired_refresh_tokens FOR SELECT TO riffle_accounts
    USING (secret_sha256 = kernel.presented());
-- Kept for as long as a session may sit unused, after which presenting one is simply refused.
CREATE POLICY expired ON retired_refresh_tokens TO riffle_accounts
    USING (retired_at < now() - interval '30 days');

ALTER TABLE access_log
    DROP CONSTRAINT access_log_actor_check,
    ADD CONSTRAINT access_log_actor_check CHECK (actor IN ('token', 'staff', 'app'));
