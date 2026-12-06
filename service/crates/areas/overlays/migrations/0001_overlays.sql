-- Stream overlays: a page a streamer adds to their broadcast that shows one of their lists,
-- or their seat in a draft, as it changes. Each is made for one channel, is off until its
-- owner turns it on, and is read with a token of its own, of which only the digest is kept.

SELECT kernel.install_rate_counters();

CREATE TABLE overlays (
    overlay_id uuid PRIMARY KEY,
    user_id uuid NOT NULL,
    channel text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('list', 'draft')),
    -- What the overlay shows: a list's id, or a table's id.
    sources jsonb NOT NULL CHECK (jsonb_typeof(sources) = 'object'),
    token_sha256 text NOT NULL UNIQUE,
    enabled boolean NOT NULL DEFAULT false,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON overlays (user_id);
SELECT kernel.owned_by_user('overlays');
CREATE POLICY presented ON overlays FOR SELECT TO riffle_overlays
    USING (token_sha256 = kernel.presented() AND enabled);
