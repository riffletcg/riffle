-- A handle a user claims as theirs in a source's public results, such as their online name on
-- a tournament site. A claim hides the handle's results at once, since hiding harms no one.
-- Showing them, linked to the user, needs proof: the service found the claim's code on the
-- handle's profile page at the source, and the claim is verified. A verified claim decides for
-- its handle; until one is, any claim of it hides it.
CREATE TABLE handle_claims (
    claim_id uuid PRIMARY KEY,
    user_id uuid NOT NULL,
    source text NOT NULL,
    handle text NOT NULL,
    -- The code the user places on their profile at the source. It is meant to be published,
    -- so it is kept as it is.
    proof text NOT NULL,
    state text NOT NULL DEFAULT 'hidden' CHECK (state IN ('hidden', 'verified')),
    claimed_at timestamptz NOT NULL DEFAULT now(),
    verified_at timestamptz,
    UNIQUE (user_id, source, handle)
);
CREATE INDEX ON handle_claims (source, handle);
SELECT kernel.owned_by_user('handle_claims');
