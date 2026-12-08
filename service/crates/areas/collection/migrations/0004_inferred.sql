-- Whether a transaction was inferred rather than recorded: split from one card's day of
-- gains and losses, as the platform books the owner's exports. Empty where the device that
-- wrote it does not say.
ALTER TABLE ledger_transactions ADD COLUMN inferred boolean;
