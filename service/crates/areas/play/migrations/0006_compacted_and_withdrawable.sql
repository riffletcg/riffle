-- A superseded change goes after ninety days, and a contributor's shared results go when they
-- stop sharing them or erase their account.
SELECT kernel.compact_changes();
SELECT kernel.withdrawable_consented();
