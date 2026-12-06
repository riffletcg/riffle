-- Social: the names people show each other, who follows whom, likes, comments, and the
-- groups people play and test in.

SELECT kernel.install_outbox();
SELECT kernel.install_rate_counters();

CREATE TABLE profiles (
    user_id uuid PRIMARY KEY,
    -- Normalised as the core normalises handles, so two that look alike are one.
    handle text NOT NULL UNIQUE,
    display_name text NOT NULL,
    bio text NOT NULL DEFAULT '',
    -- One of a fixed set: users' own pictures are not shown to others.
    avatar text NOT NULL DEFAULT 'plain',
    public boolean NOT NULL DEFAULT false,
    -- What moderation says of its text: shown, held for the check, or hidden by a decision.
    state text NOT NULL DEFAULT 'shown' CHECK (state IN ('shown', 'held', 'hidden')),
    created_at timestamptz NOT NULL DEFAULT now()
);
SELECT kernel.owned_by_user('profiles');
CREATE POLICY shown ON profiles FOR SELECT TO riffle_social USING (public AND state = 'shown');
SELECT kernel.moderated('profiles');

CREATE TABLE follows (
    follower_id uuid NOT NULL,
    followed_id uuid NOT NULL REFERENCES profiles ON DELETE CASCADE,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (follower_id, followed_id),
    CHECK (follower_id <> followed_id)
);
CREATE INDEX ON follows (followed_id);
SELECT kernel.owned_by_user('follows', 'follower_id');
CREATE POLICY followed ON follows FOR SELECT TO riffle_social USING (followed_id = kernel.acting_user());
CREATE POLICY erasure_of_followed ON follows TO riffle_erasure USING (followed_id = kernel.acting_user());

-- A like is on something public, and is itself public: anyone may count them.
CREATE TABLE likes (
    user_id uuid NOT NULL,
    kind text NOT NULL,
    target_id uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (kind, target_id, user_id)
);
SELECT kernel.owned_by_user('likes');
CREATE POLICY counted ON likes FOR SELECT TO riffle_social USING (true);

CREATE TABLE comments (
    comment_id uuid PRIMARY KEY,
    author_id uuid NOT NULL,
    kind text NOT NULL,
    target_id uuid NOT NULL,
    body text NOT NULL,
    state text NOT NULL DEFAULT 'shown' CHECK (state IN ('shown', 'held', 'hidden')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON comments (kind, target_id, comment_id);
SELECT kernel.owned_by_user('comments', 'author_id');
CREATE POLICY shown ON comments FOR SELECT TO riffle_social USING (state = 'shown');
SELECT kernel.moderated('comments');

CREATE TABLE playgroups (
    group_id uuid PRIMARY KEY,
    owner_id uuid NOT NULL,
    name text NOT NULL,
    kind text NOT NULL CHECK (kind IN ('playgroup', 'testing_team')),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE group_members (
    group_id uuid NOT NULL REFERENCES playgroups ON DELETE CASCADE,
    user_id uuid NOT NULL,
    role text NOT NULL CHECK (role IN ('owner', 'member')),
    joined_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (group_id, user_id)
);
CREATE INDEX ON group_members (user_id);

-- The decks a group tests against, by format.
CREATE TABLE gauntlets (
    group_id uuid NOT NULL REFERENCES playgroups ON DELETE CASCADE,
    format text NOT NULL,
    archetypes jsonb NOT NULL,
    PRIMARY KEY (group_id, format)
);

-- Whether the acting user is in a group. A policy on the members' table cannot ask that
-- table itself, so this asks as the tables' owner, who is given this one reading and
-- answers only yes or no about the acting user.
CREATE FUNCTION member_of(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = social, pg_temp
AS $$ SELECT EXISTS (SELECT FROM group_members WHERE group_id = asked AND user_id = kernel.acting_user()) $$;
CREATE FUNCTION owner_of(asked uuid) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = social, pg_temp
AS $$ SELECT EXISTS (SELECT FROM playgroups WHERE group_id = asked AND owner_id = kernel.acting_user()) $$;

SELECT kernel.protect('playgroups');
GRANT SELECT, INSERT, UPDATE, DELETE ON playgroups TO riffle_social;
CREATE POLICY owned ON playgroups TO riffle_social
    USING (owner_id = kernel.acting_user())
    WITH CHECK (owner_id = kernel.acting_user());
CREATE POLICY joined ON playgroups FOR SELECT TO riffle_social USING (member_of(group_id));
CREATE POLICY asked ON playgroups FOR SELECT TO riffle_social_migrate USING (true);
SELECT kernel.erasable('playgroups', 'owner_id = kernel.acting_user()');

SELECT kernel.protect('group_members');
GRANT SELECT, INSERT, UPDATE, DELETE ON group_members TO riffle_social;
CREATE POLICY together ON group_members FOR SELECT TO riffle_social USING (member_of(group_id));
CREATE POLICY run_by_owner ON group_members TO riffle_social
    USING (owner_of(group_id))
    WITH CHECK (owner_of(group_id));
CREATE POLICY leaves ON group_members FOR DELETE TO riffle_social USING (user_id = kernel.acting_user());
CREATE POLICY asked ON group_members FOR SELECT TO riffle_social_migrate USING (true);
SELECT kernel.erasable('group_members', 'user_id = kernel.acting_user() OR owner_of(group_id)');

SELECT kernel.protect('gauntlets');
GRANT SELECT, INSERT, UPDATE, DELETE ON gauntlets TO riffle_social;
CREATE POLICY together ON gauntlets FOR SELECT TO riffle_social USING (member_of(group_id));
CREATE POLICY run_by_owner ON gauntlets TO riffle_social
    USING (owner_of(group_id))
    WITH CHECK (owner_of(group_id));
SELECT kernel.erasable('gauntlets', 'owner_of(group_id)');

REVOKE ALL ON FUNCTION member_of(uuid), owner_of(uuid) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION member_of(uuid), owner_of(uuid) TO riffle_social, riffle_erasure;
