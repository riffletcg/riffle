-- What a consent is held by: the user's own agreement, or only the apps whose grants needed
-- it. Revoking a grant takes back each consent no other grant and no agreement of the user's
-- own still holds. A consent made before this was the user's own.
ALTER TABLE consents ADD COLUMN by_user boolean NOT NULL DEFAULT true;

-- Whether Riffle has checked an app that registered itself. The consent page marks one it
-- has not as unverified.
ALTER TABLE clients ADD COLUMN verified boolean NOT NULL DEFAULT false;
GRANT UPDATE (verified) ON clients TO riffle_accounts;

-- An event's judge reads a player's submitted list, and the player's access log says so.
ALTER TABLE access_log
    DROP CONSTRAINT access_log_actor_check,
    ADD CONSTRAINT access_log_actor_check CHECK (actor IN ('token', 'staff', 'app', 'judge'));
