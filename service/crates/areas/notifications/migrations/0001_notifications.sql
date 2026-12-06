-- Notifications: what a user is told, and where else they asked to be told it.

SELECT kernel.install_rate_counters();

-- A channel besides the app that a user chose for a kind of notice.
CREATE TABLE subscriptions (
    subscription_id uuid PRIMARY KEY,
    user_id uuid NOT NULL,
    -- The kind of notice, such as `moderation.decision`, or `*` for every kind.
    kind text NOT NULL,
    channel text NOT NULL CHECK (channel IN ('email', 'push', 'webhook')),
    -- A push token or a webhook's address. Email goes to the account's own address.
    endpoint text,
    -- What a webhook's deliveries are signed with. It is kept as it is, because signing
    -- needs it; it opens nothing of the user's.
    secret text,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK ((channel = 'email') = (endpoint IS NULL)),
    CHECK ((channel = 'webhook') = (secret IS NOT NULL))
);
CREATE UNIQUE INDEX subscriptions_once ON subscriptions (user_id, kind, channel, coalesce(endpoint, ''));
SELECT kernel.owned_by_user('subscriptions');

-- Each notice sent, by channel. The rows with channel `in_app` are the list a user reads.
CREATE TABLE deliveries (
    delivery_id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id uuid NOT NULL,
    kind text NOT NULL,
    payload jsonb NOT NULL,
    channel text NOT NULL CHECK (channel IN ('in_app', 'email', 'push', 'webhook')),
    state text NOT NULL CHECK (state IN ('delivered', 'failed')),
    created_at timestamptz NOT NULL DEFAULT now(),
    read_at timestamptz
);
CREATE INDEX ON deliveries (user_id, delivery_id DESC);
SELECT kernel.owned_by_user('deliveries');
