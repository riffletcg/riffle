-- The private players dataset of the releases: each player the metagame's results name by
-- pseudonym, with their handle at the source and whether it may be shown, and each source
-- with whether its handles may be shown and the address of a player's profile page there.
-- It is loaded the way the catalog is, from the private channel, which only the service reads.
SELECT kernel.install_releases();

CREATE TABLE players (
    release text NOT NULL,
    player_id text NOT NULL,
    source text NOT NULL,
    handle text NOT NULL,
    show_handle boolean NOT NULL,
    PRIMARY KEY (release, player_id)
) PARTITION BY LIST (release);

CREATE TABLE player_sources (
    release text NOT NULL,
    source text NOT NULL,
    show_handle boolean NOT NULL,
    -- The profile page's address, with {handle} where the handle goes; empty where the source
    -- has no page a player can edit, so a claim of its handles cannot be verified.
    profile_url text NOT NULL,
    PRIMARY KEY (release, source)
) PARTITION BY LIST (release);

SELECT kernel.release_table('players', tbl)
FROM unnest(ARRAY['players', 'player_sources']::regclass[]) AS tbl;

-- Whether the claims of a handle hide it: any claim does, until one is verified, which then
-- decides for the handle. Whoever shows a handle asks, and learns nothing of who claimed it.
GRANT SELECT ON handle_claims TO riffle_accounts_definer;
CREATE POLICY defined ON handle_claims FOR SELECT TO riffle_accounts_definer USING (true);
CREATE FUNCTION claims_hide(of_source text, of_handle text) RETURNS boolean
LANGUAGE sql STABLE SECURITY DEFINER SET search_path = accounts, pg_temp
AS $$
    SELECT EXISTS (SELECT FROM handle_claims WHERE source = of_source AND handle = of_handle)
       AND NOT EXISTS (
           SELECT FROM handle_claims
           WHERE source = of_source AND handle = of_handle AND state = 'verified'
       )
$$;
REVOKE ALL ON FUNCTION claims_hide(text, text) FROM PUBLIC;
GRANT EXECUTE ON FUNCTION claims_hide(text, text) TO riffle_accounts;
ALTER FUNCTION claims_hide(text, text) OWNER TO riffle_accounts_definer;
