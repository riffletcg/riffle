-- Lists: folders, lists, and the versions a list is saved as, each synced from a person's
-- devices, and the links a list is shared by.
--
-- A synced row is sealed (a key id and ciphertext the service cannot read) unless its owner
-- let the service read rows of its kind; only then does it have columns, and only then can
-- it be shared. A version's text is the core's list text, read into entries when it is kept.

SELECT kernel.install_rate_counters();
SELECT kernel.install_changes();

CREATE TABLE folders (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    name text,
    parent_id text,
    PRIMARY KEY (space_id, row_id)
);
SELECT kernel.synced('folders', ARRAY['name']);

CREATE TABLE lists (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    name text,
    game text,
    kind text CHECK (kind IN ('deck', 'army', 'cube')),
    format text,
    folder_id text,
    visibility text CHECK (visibility IN ('private', 'link', 'group', 'public')),
    PRIMARY KEY (space_id, row_id)
);
CREATE INDEX ON lists (game, updated_at DESC) WHERE visibility = 'public';
SELECT kernel.synced('lists', ARRAY['name', 'game', 'visibility']);

CREATE TABLE list_versions (
    space_id uuid NOT NULL,
    row_id text NOT NULL,
    version integer NOT NULL,
    number bigint NOT NULL,
    updated_at timestamptz NOT NULL,
    key_id text,
    ciphertext text,
    list_id text,
    name text,
    game text,
    kind text,
    format text,
    text text,
    parent_version text,
    saved_at timestamptz,
    PRIMARY KEY (space_id, row_id)
);
CREATE INDEX ON list_versions (space_id, list_id, number DESC);
SELECT kernel.synced('list_versions', ARRAY['list_id', 'game', 'text']);

-- The lines of a readable version, as the core reads its text, each with the item its name
-- is in the release it was read against.
CREATE TABLE list_entries (
    space_id uuid NOT NULL,
    version_id text NOT NULL,
    line integer NOT NULL,
    count integer NOT NULL,
    name text NOT NULL,
    section text NOT NULL,
    item_id text,
    set_code text,
    collector_number text,
    finish text,
    PRIMARY KEY (space_id, version_id, line),
    FOREIGN KEY (space_id, version_id) REFERENCES list_versions ON DELETE CASCADE
);
SELECT kernel.owned_by_space('list_entries');

-- A secret link to one list. Only its digest is kept.
CREATE TABLE list_links (
    digest text PRIMARY KEY,
    space_id uuid NOT NULL,
    list_id text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ON list_links (space_id, list_id);
SELECT kernel.owned_by_space('list_links');
CREATE POLICY presented ON list_links FOR SELECT TO riffle_lists USING (digest = kernel.presented());

-- Who else may read a list: anyone, when it is public, and whoever holds a link to it, when
-- it is shared by link or public. A version and its lines are readable with their list.
CREATE POLICY public ON lists FOR SELECT TO riffle_lists USING (visibility = 'public');
CREATE POLICY linked ON lists FOR SELECT TO riffle_lists USING (
    visibility IN ('link', 'public') AND EXISTS (
        SELECT FROM list_links l WHERE l.space_id = lists.space_id AND l.list_id = lists.row_id
    )
);
CREATE POLICY shared ON list_versions FOR SELECT TO riffle_lists USING (
    EXISTS (SELECT FROM lists l WHERE l.space_id = list_versions.space_id AND l.row_id = list_versions.list_id)
);
CREATE POLICY shared ON list_entries FOR SELECT TO riffle_lists USING (
    EXISTS (
        SELECT FROM list_versions v WHERE v.space_id = list_entries.space_id AND v.row_id = list_entries.version_id
    )
);
