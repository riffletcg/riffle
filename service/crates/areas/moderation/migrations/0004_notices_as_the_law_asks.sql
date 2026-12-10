-- A copyright notice holds what 17 U.S.C. 512(c)(3) asks of a claimant: the work, the
-- material (the kind and id the notice names), the claimant's name, postal address, phone,
-- and email, and their typed full name as a signature. Its two statements, of good faith and
-- of accuracy and authority under penalty of perjury, are affirmed before a notice is kept,
-- so the claimant's own words give way to them. No notice was received while public content
-- was off, so none predates these columns.
--
-- A notice hides the text at once and tells its author. Staff uphold it, which keeps the text
-- hidden and counts against the author until the text is shown again, or reject it, which
-- shows the text again. A counter-notice holds what 512(g)(3) asks of the author: their name,
-- postal address, and phone, and their typed full name, its two statements affirmed before it
-- is kept. It is sent on to the claimant, and the text is shown again on the day it sets
-- unless staff mark first that the claimant went to court.
ALTER TABLE takedowns
    DROP COLUMN statement,
    DROP COLUMN counter_notice,
    ADD COLUMN claimant_address text NOT NULL,
    ADD COLUMN claimant_phone text NOT NULL,
    ADD COLUMN signature text NOT NULL,
    ADD COLUMN upheld_at timestamptz,
    -- Null once the author's account is erased, as the author is.
    ADD COLUMN counter_name text,
    ADD COLUMN counter_address text,
    ADD COLUMN counter_phone text,
    ADD COLUMN counter_signature text,
    ADD COLUMN countered_at timestamptz,
    -- When the counter-notice was sent on to the claimant: by mail, or by staff by hand while
    -- no mail provider is configured.
    ADD COLUMN forwarded_at timestamptz,
    ADD COLUMN restore_after timestamptz,
    ADD COLUMN court_action_at timestamptz,
    ADD COLUMN restored_at timestamptz,
    DROP CONSTRAINT takedowns_state_check,
    ADD CONSTRAINT takedowns_state_check
        CHECK (state IN ('received', 'upheld', 'rejected', 'countered', 'in_court', 'restored')),
    ADD CONSTRAINT countered_before_restored CHECK (restore_after IS NULL OR countered_at IS NOT NULL);

-- An author's upheld notices whose text was not shown again end their posting at three.
CREATE INDEX ON takedowns (author_id) WHERE upheld_at IS NOT NULL AND restored_at IS NULL;
CREATE INDEX ON takedowns (restore_after) WHERE state = 'countered';
