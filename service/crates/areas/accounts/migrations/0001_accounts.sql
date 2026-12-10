-- Accounts: who a person is to the service, how they prove it, what they agreed to, and the
-- wrapped keys of their private data.
--
-- Every table holds rows that each belong to one account, and row-level security shows a
-- transaction only the rows of the account it acts for. Signing in starts with nobody acting,
-- so the tables a sign-in reads have one more policy: a row is shown to whoever presents the
-- secret it was made for (a session token, a link from an email, a passkey's id), by the
-- secret's digest.

SELECT kernel.install_outbox();
SELECT kernel.install_idempotency();
SELECT kernel.install_rate_counters();

CREATE TABLE users (
    user_id uuid PRIMARY KEY,
    -- Lower-cased. Null once the account is erased, when the row stays only so that what
    -- other people hold can say "deleted user".
    email text UNIQUE,
    created_at timestamptz NOT NULL DEFAULT now(),
    trust_level smallint NOT NULL DEFAULT 0,
    -- Inert until funding is decided.
    supporter boolean NOT NULL DEFAULT false,
    staff boolean NOT NULL DEFAULT false,
    deleted_at timestamptz
);
SELECT kernel.protect('users');
GRANT SELECT, INSERT, UPDATE ON users TO riffle_accounts;
CREATE POLICY own ON users TO riffle_accounts
    USING (user_id = kernel.acting_user())
    WITH CHECK (user_id = kernel.acting_user());
CREATE POLICY presented ON users FOR SELECT TO riffle_accounts
    USING (encode(sha256(convert_to(email, 'UTF8')), 'hex') = kernel.presented());
SELECT kernel.erasable('users', 'user_id = kernel.acting_user()');

CREATE TABLE spaces (
    -- Equal to its owner's id for now: one person, one space.
    space_id uuid PRIMARY KEY,
    owner_id uuid NOT NULL REFERENCES users,
    kind text NOT NULL DEFAULT 'personal' CHECK (kind IN ('personal', 'business')),
    home_currency text NOT NULL DEFAULT 'USD',
    jurisdiction text,
    cost_method text,
    printing_rule jsonb
);
SELECT kernel.owned_by_user('spaces', 'owner_id');

CREATE TABLE passkeys (
    credential_id bytea PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    name text NOT NULL,
    -- The credential as the passkey library keeps it: its public key and counters.
    passkey jsonb NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_used_at timestamptz
);
SELECT kernel.owned_by_user('passkeys');
CREATE POLICY presented ON passkeys FOR SELECT TO riffle_accounts
    USING (encode(sha256(credential_id), 'hex') = kernel.presented());

-- A passkey ceremony between its two requests. It is kept here and not in memory, so any
-- copy of the service can finish what another began.
CREATE TABLE ceremonies (
    ceremony_sha256 text PRIMARY KEY,
    kind text NOT NULL CHECK (kind IN ('registration', 'authentication')),
    user_id uuid,
    state jsonb NOT NULL,
    expires_at timestamptz NOT NULL
);
SELECT kernel.protect('ceremonies');
GRANT SELECT, INSERT, DELETE ON ceremonies TO riffle_accounts;
CREATE POLICY presented ON ceremonies TO riffle_accounts
    USING (ceremony_sha256 = kernel.presented())
    WITH CHECK (true);
CREATE POLICY expired ON ceremonies TO riffle_accounts USING (expires_at < now());
SELECT kernel.erasable('ceremonies', 'user_id = kernel.acting_user()');

CREATE TABLE email_links (
    link_sha256 text PRIMARY KEY,
    -- The digest of a secret left in the browser or device that asked for the link, so that
    -- the link opens nowhere else.
    binder_sha256 text NOT NULL,
    email text NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('sign_in', 'sign_up', 'change_email')),
    user_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    used_at timestamptz
);
SELECT kernel.protect('email_links');
GRANT SELECT, INSERT, UPDATE, DELETE ON email_links TO riffle_accounts;
CREATE POLICY presented ON email_links TO riffle_accounts
    USING (link_sha256 = kernel.presented())
    WITH CHECK (true);
CREATE POLICY expired ON email_links TO riffle_accounts USING (expires_at < now());
-- An erasure takes the links sent to the account's address too, whoever they were made for.
SELECT kernel.erasable(
    'email_links',
    'user_id = kernel.acting_user()
     OR email = (SELECT u.email FROM users u WHERE u.user_id = kernel.acting_user())'
);

CREATE TABLE sessions (
    session_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    kind text NOT NULL CHECK (kind IN ('browser', 'device')),
    -- The digest of the browser's cookie, or of a device's refresh token.
    secret_sha256 text NOT NULL UNIQUE,
    -- The digest of a device's current access token, which is short-lived.
    access_sha256 text UNIQUE,
    access_expires_at timestamptz,
    method text NOT NULL CHECK (method IN ('passkey', 'email_link')),
    user_agent text NOT NULL,
    ip_prefix text,
    created_at timestamptz NOT NULL DEFAULT now(),
    authenticated_at timestamptz NOT NULL DEFAULT now(),
    last_seen_at timestamptz NOT NULL DEFAULT now(),
    -- When it ends if it is not used again before then.
    idle_until timestamptz NOT NULL,
    -- When it ends whatever its use.
    expires_at timestamptz NOT NULL
);
SELECT kernel.owned_by_user('sessions');
CREATE POLICY presented ON sessions FOR SELECT TO riffle_accounts
    USING (kernel.presented() IN (secret_sha256, access_sha256));
CREATE POLICY expired ON sessions TO riffle_accounts
    USING (least(expires_at, idle_until) < now());

CREATE TABLE tokens (
    token_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    name text NOT NULL,
    token_sha256 text NOT NULL UNIQUE,
    scopes text[] NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    last_used_at timestamptz,
    revoked_at timestamptz
);
SELECT kernel.owned_by_user('tokens');
CREATE POLICY presented ON tokens FOR SELECT TO riffle_accounts
    USING (token_sha256 = kernel.presented());

-- Every time a token or a member of staff reached a user's data.
CREATE TABLE access_log (
    entry_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id uuid NOT NULL,
    actor text NOT NULL CHECK (actor IN ('token', 'staff')),
    actor_id uuid NOT NULL,
    action text NOT NULL,
    at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON access_log (user_id, entry_id DESC);
SELECT kernel.protect('access_log');
GRANT SELECT, INSERT, DELETE ON access_log TO riffle_accounts;
CREATE POLICY own ON access_log FOR SELECT TO riffle_accounts USING (user_id = kernel.acting_user());
CREATE POLICY written ON access_log FOR INSERT TO riffle_accounts WITH CHECK (user_id = kernel.acting_user());
CREATE POLICY kept_a_year ON access_log FOR DELETE TO riffle_accounts USING (at < now() - interval '1 year');
SELECT kernel.erasable('access_log', 'user_id = kernel.acting_user()');

CREATE TABLE security_events (
    event_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id uuid NOT NULL,
    kind text NOT NULL,
    at timestamptz NOT NULL DEFAULT now(),
    ip_prefix text,
    detail jsonb NOT NULL DEFAULT '{}'
);
CREATE INDEX ON security_events (user_id, event_id DESC);
SELECT kernel.protect('security_events');
GRANT SELECT, INSERT, DELETE ON security_events TO riffle_accounts;
CREATE POLICY own ON security_events FOR SELECT TO riffle_accounts USING (user_id = kernel.acting_user());
CREATE POLICY written ON security_events FOR INSERT TO riffle_accounts WITH CHECK (user_id = kernel.acting_user());
CREATE POLICY kept_a_year ON security_events FOR DELETE TO riffle_accounts USING (at < now() - interval '1 year');
SELECT kernel.erasable('security_events', 'user_id = kernel.acting_user()');

CREATE TABLE consents (
    consent_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    purpose text NOT NULL,
    -- The version of the words the user agreed to.
    text_version text NOT NULL,
    granted_at timestamptz NOT NULL DEFAULT now(),
    revoked_at timestamptz
);
CREATE UNIQUE INDEX consents_one_in_force ON consents (user_id, purpose) WHERE revoked_at IS NULL;
SELECT kernel.owned_by_user('consents');

-- The key store. Everything in these three tables was wrapped on the user's device with a
-- key the service has never held, so none of it can be opened here. Deleting an account's
-- rows is what makes every copy of its private data unreadable.
CREATE TABLE account_keys (
    user_id uuid PRIMARY KEY REFERENCES users,
    key_id text NOT NULL,
    wrapped_by_recovery text NOT NULL,
    recovery_wrapped_by_master text NOT NULL,
    wrapped_by_passphrase text,
    kdf_params jsonb,
    public_key text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((wrapped_by_passphrase IS NULL) = (kdf_params IS NULL))
);
SELECT kernel.owned_by_user('account_keys');

-- The master key wrapped by a key only one passkey can derive.
CREATE TABLE passkey_wraps (
    credential_id bytea PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    key_id text NOT NULL,
    wrapped_by_prf text NOT NULL
);
SELECT kernel.owned_by_user('passkey_wraps');

CREATE TABLE space_keys (
    space_id uuid NOT NULL,
    key_id text NOT NULL,
    wrapped_by_master text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- Set when a newer key encrypts new writes; rows under this one are re-encrypted by a
    -- device in time.
    retired_at timestamptz,
    PRIMARY KEY (space_id, key_id)
);
SELECT kernel.owned_by_space('space_keys');

-- A new device asking a signed-in one for the master key.
CREATE TABLE device_approvals (
    request_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users,
    new_device_public_key text NOT NULL,
    -- The master key sealed to the new device's key, which only that device can open.
    sealed_master_key text,
    approved_by_session uuid,
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'approved', 'refused', 'expired')),
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    CHECK ((state = 'approved') = (sealed_master_key IS NOT NULL))
);
SELECT kernel.owned_by_user('device_approvals');

-- Which accounts were erased and when, and nothing else. The same line goes to a log kept
-- outside the database, which is what is applied again after a restore.
CREATE TABLE erasures (
    user_id uuid PRIMARY KEY,
    erased_at timestamptz NOT NULL
);
SELECT kernel.shared('erasures', 'SELECT');
GRANT SELECT, INSERT ON erasures TO riffle_erasure;
CREATE POLICY recorded ON erasures TO riffle_erasure
    USING (true)
    WITH CHECK (user_id = kernel.acting_user());
