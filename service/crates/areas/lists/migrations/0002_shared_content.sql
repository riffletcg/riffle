-- What people show each other through lists: a list shared with a group, items of a
-- person's own making, the people who edit a list with its owner, and suggestions others
-- send its owner. Every text another person sees passes moderation first. And the feed of
-- rows a person chose to share with Riffle's database.

SELECT kernel.install_consented();

-- A list shared with a group names the group, whose members may read it.
ALTER TABLE lists ADD COLUMN group_id uuid;
ALTER TABLE lists ADD CONSTRAINT group_named
    CHECK (key_id IS NOT NULL OR (visibility = 'group') = (group_id IS NOT NULL));

-- An item a person made: a homebrew card, or a real card with art of their own, which keeps
-- the real card's rules through `based_on_item_id`. It never enters the catalog.
CREATE TABLE custom_items (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    game_id text,
    component text,
    based_on_item_id text,
    name text,
    faces jsonb CHECK (jsonb_typeof(faces) = 'array'),
    costs jsonb,
    visibility text CHECK (visibility IN ('private', 'group', 'public')),
    group_id uuid,
    PRIMARY KEY (space_id, row_id),
    CHECK (key_id IS NOT NULL OR (visibility = 'group') = (group_id IS NOT NULL))
);
SELECT kernel.synced('custom_items', ARRAY['game_id', 'component', 'name', 'faces', 'visibility']);

-- What moderation said of a shared row, kept apart from the row, which each change
-- replaces. A shared row with no line here was never put before anyone to check.
CREATE TABLE moderated (
    shown_id uuid PRIMARY KEY,
    space_id uuid NOT NULL,
    entity text NOT NULL,
    row_id text NOT NULL,
    author_id uuid NOT NULL,
    -- The text that was checked, which a person deciding on it reads.
    text text NOT NULL,
    state text NOT NULL CHECK (state IN ('shown', 'held', 'hidden')),
    UNIQUE (space_id, entity, row_id)
);
SELECT kernel.owned_by_space('moderated');
SELECT kernel.moderated('moderated');
CREATE POLICY asked ON moderated FOR SELECT TO riffle_lists_migrate USING (true);

-- Whether a shared row may be shown to someone other than its owner. A policy cannot read
-- the table above for every reader, so this reads it as the table's owner and answers only
-- yes or no.
CREATE FUNCTION shown(space uuid, kind text, asked text) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = lists, pg_temp
AS $$
    SELECT NOT EXISTS (
        SELECT FROM moderated WHERE space_id = space AND entity = kind AND row_id = asked AND state <> 'shown'
    )
$$;
REVOKE ALL ON FUNCTION shown(uuid, text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION shown(uuid, text, text) TO riffle_lists;

-- The people a list's owner asked to edit it with them.
CREATE TABLE list_collaborators (
    space_id uuid NOT NULL,
    list_id text NOT NULL,
    user_id uuid NOT NULL,
    role text NOT NULL DEFAULT 'editor' CHECK (role IN ('editor')),
    added_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (space_id, list_id, user_id)
);
CREATE INDEX ON list_collaborators (user_id);
SELECT kernel.owned_by_space('list_collaborators');
CREATE POLICY collaborator ON list_collaborators FOR SELECT TO riffle_lists USING (user_id = kernel.acting_user());
CREATE POLICY erasure_of_collaborator ON list_collaborators TO riffle_erasure USING (user_id = kernel.acting_user());

-- Who besides its owner may read a shared row: anyone when it is public, and a group's
-- members when it is shared with their group, unless moderation holds or hides it.
CREATE FUNCTION share_with_others(tbl regclass, entity text) RETURNS void
LANGUAGE plpgsql
AS $$
BEGIN
    EXECUTE format(
        'CREATE POLICY public ON %s FOR SELECT TO riffle_lists USING (visibility = %L AND shown(space_id, %L, row_id))',
        tbl, 'public', entity
    );
    EXECUTE format(
        'CREATE POLICY grouped ON %s FOR SELECT TO riffle_lists '
        'USING (visibility = %L AND group_id = ANY (kernel.acting_groups()) AND shown(space_id, %L, row_id))',
        tbl, 'group', entity
    );
END
$$;

DROP POLICY public ON lists;
DROP POLICY linked ON lists;
SELECT share_with_others('lists', 'lists');
SELECT share_with_others('custom_items', 'custom_items');
DROP FUNCTION share_with_others(regclass, text);
CREATE POLICY linked ON lists FOR SELECT TO riffle_lists USING (
    visibility IN ('link', 'public') AND shown(space_id, 'lists', row_id) AND EXISTS (
        SELECT FROM list_links l WHERE l.space_id = lists.space_id AND l.list_id = lists.row_id
    )
);
CREATE POLICY collaborating ON lists FOR SELECT TO riffle_lists USING (
    key_id IS NULL AND shown(space_id, 'lists', row_id) AND EXISTS (
        SELECT FROM list_collaborators c
        WHERE c.space_id = lists.space_id AND c.list_id = lists.row_id AND c.user_id = kernel.acting_user()
    )
);

-- A change someone suggests to a list they can read: cards to add and to cut, and a note.
CREATE TABLE suggestions (
    suggestion_id uuid PRIMARY KEY,
    space_id uuid NOT NULL,
    list_id text NOT NULL,
    author_id uuid NOT NULL,
    adds jsonb NOT NULL CHECK (jsonb_typeof(adds) = 'array'),
    cuts jsonb NOT NULL CHECK (jsonb_typeof(cuts) = 'array'),
    note text NOT NULL,
    state text NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'accepted', 'declined')),
    moderation text NOT NULL DEFAULT 'shown' CHECK (moderation IN ('shown', 'held', 'hidden')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON suggestions (space_id, list_id, created_at);
SELECT kernel.owned_by_user('suggestions', 'author_id');
CREATE POLICY received ON suggestions FOR SELECT TO riffle_lists
    USING (space_id = kernel.acting_space() AND moderation = 'shown');
CREATE POLICY answered ON suggestions FOR UPDATE TO riffle_lists
    USING (space_id = kernel.acting_space() AND moderation = 'shown')
    WITH CHECK (space_id = kernel.acting_space());
SELECT kernel.moderated('suggestions');
CREATE POLICY erasure_of_list ON suggestions TO riffle_erasure USING (space_id = kernel.acting_space());
