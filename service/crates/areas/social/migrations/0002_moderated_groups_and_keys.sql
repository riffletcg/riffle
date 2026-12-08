-- A group's name and what a group tests against are shown to its members, so each passes
-- moderation, and one held or hidden is seen by the group's owner alone. And each write a
-- client may send again keeps its first result under the client's key (ADR 0044).

SELECT kernel.install_idempotency();

ALTER TABLE playgroups
    ADD COLUMN moderation text NOT NULL DEFAULT 'shown' CHECK (moderation IN ('shown', 'held', 'hidden'));
DROP POLICY joined ON playgroups;
CREATE POLICY joined ON playgroups FOR SELECT TO riffle_social
    USING (member_of(group_id) AND moderation = 'shown');
SELECT kernel.moderated('playgroups');

-- A gauntlet keeps one id through its versions, so a decision about it reaches the next one.
ALTER TABLE gauntlets
    ADD COLUMN gauntlet_id uuid NOT NULL UNIQUE DEFAULT gen_random_uuid(),
    ADD COLUMN moderation text NOT NULL DEFAULT 'shown' CHECK (moderation IN ('shown', 'held', 'hidden'));
DROP POLICY together ON gauntlets;
CREATE POLICY together ON gauntlets FOR SELECT TO riffle_social
    USING (member_of(group_id) AND moderation = 'shown');
SELECT kernel.moderated('gauntlets');
