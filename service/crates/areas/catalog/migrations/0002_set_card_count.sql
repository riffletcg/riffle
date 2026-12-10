-- How many cards a set has, as the release counts them: the distinct collector numbers among
-- the printings it holds now. Empty where it holds none.
ALTER TABLE sets ADD COLUMN card_count integer;
