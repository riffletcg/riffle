-- Moderation: what was reported, what waits for a person to look at it, who blocked whom,
-- and copyright notices.
--
-- A request acting for a user sees only that user's own reports and blocks. The area's own
-- work (adding up the reports on a text, holding a text for review) runs in a transaction
-- that acts for nobody, which the `system` policies admit; no request's identity is ever
-- set on one. Staff read the reports and the queue through a role of their own.

SELECT kernel.install_rate_counters();

-- A table the area's own work reads whole, and staff read and decide.
CREATE FUNCTION worked(tbl regclass) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    PERFORM kernel.protect(tbl);
    EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %s TO riffle_moderation', tbl);
    EXECUTE format(
        'CREATE POLICY system ON %s TO riffle_moderation USING (kernel.acting_user() IS NULL)', tbl
    );
    EXECUTE format('GRANT SELECT, UPDATE ON %s TO riffle_staff', tbl);
    EXECUTE format('CREATE POLICY staff ON %s TO riffle_staff USING (true)', tbl);
END
$$;

CREATE TABLE blocks (
    blocker_id uuid NOT NULL,
    blocked_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (blocker_id, blocked_id),
    CHECK (blocker_id <> blocked_id)
);
SELECT kernel.owned_by_user('blocks', 'blocker_id');
CREATE POLICY erasure_of_blocked ON blocks TO riffle_erasure USING (blocked_id = kernel.acting_user());

CREATE TABLE reports (
    report_id uuid PRIMARY KEY,
    -- Null once the reporter's account is erased: the report stands without them.
    reporter_id uuid,
    kind text NOT NULL,
    target_id uuid NOT NULL,
    author_id uuid NOT NULL,
    reason text NOT NULL CHECK (reason IN ('spam', 'abuse', 'illegal', 'other')),
    -- The text as it was when it was reported, since its author can change it after.
    text_reported text NOT NULL,
    -- How much the report counts, by the reporter's trust level when they made it.
    weight integer NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    upheld boolean,
    UNIQUE (reporter_id, kind, target_id)
);
CREATE INDEX ON reports (kind, target_id) WHERE resolved_at IS NULL;
CREATE INDEX ON reports (author_id) WHERE upheld;
SELECT worked('reports');
CREATE POLICY own ON reports TO riffle_moderation
    USING (reporter_id = kernel.acting_user())
    WITH CHECK (reporter_id = kernel.acting_user());
SELECT kernel.erasable('reports', 'kernel.acting_user() IN (reporter_id, author_id)');
-- An erased reporter's report stands without their name. Postgres holds the changed row to
-- the role's reading policies too, so the erasure role may read a report that names no one.
CREATE POLICY erasure_unnamed ON reports FOR UPDATE TO riffle_erasure
    USING (reporter_id = kernel.acting_user()) WITH CHECK (reporter_id IS NULL);
CREATE POLICY erasure_unnamed_read ON reports FOR SELECT TO riffle_erasure USING (reporter_id IS NULL);

CREATE TABLE review_queue (
    entry_id uuid PRIMARY KEY,
    kind text NOT NULL,
    target_id uuid NOT NULL,
    author_id uuid NOT NULL,
    text text NOT NULL,
    -- Why it is here: one of a new account's first texts, the automatic check, weighted
    -- reports, or a copyright notice.
    reason text NOT NULL CHECK (reason IN ('first_texts', 'check', 'reports', 'takedown')),
    score real,
    state text NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'approved', 'removed')),
    created_at timestamptz NOT NULL DEFAULT now(),
    decided_at timestamptz,
    -- Null where the automatic check decided.
    decided_by uuid
);
CREATE INDEX ON review_queue (entry_id) WHERE state = 'pending';
CREATE INDEX ON review_queue (author_id, state);
SELECT worked('review_queue');
SELECT kernel.erasable('review_queue', 'author_id = kernel.acting_user()');

-- Copyright notices and counter-notices, kept as they were received.
CREATE TABLE takedowns (
    takedown_id uuid PRIMARY KEY,
    kind text NOT NULL,
    target_id uuid NOT NULL,
    -- Null once the author's account is erased: the notice is the claimant's and stays.
    author_id uuid,
    claimant_name text NOT NULL,
    claimant_email text NOT NULL,
    work text NOT NULL,
    statement text NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now(),
    state text NOT NULL DEFAULT 'received' CHECK (state IN ('received', 'upheld', 'rejected', 'countered')),
    counter_notice text,
    decided_at timestamptz,
    decided_by uuid
);
SELECT worked('takedowns');
CREATE POLICY own ON takedowns FOR SELECT TO riffle_moderation USING (author_id = kernel.acting_user());
CREATE POLICY countered ON takedowns FOR UPDATE TO riffle_moderation USING (author_id = kernel.acting_user());
SELECT kernel.erasable('takedowns', 'author_id = kernel.acting_user()');
-- A notice about an erased author's text stays as the claimant's record, without the author.
CREATE POLICY erasure_unnamed ON takedowns FOR UPDATE TO riffle_erasure
    USING (author_id = kernel.acting_user()) WITH CHECK (author_id IS NULL);
CREATE POLICY erasure_unnamed_read ON takedowns FOR SELECT TO riffle_erasure USING (author_id IS NULL);
