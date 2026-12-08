-- A cube's packs made by its format's recipe: named sheets of the cube's items, slots that
-- draw from them by weight, and vouchers, as the `packs` part of a format document. A draft
-- without one draws every pack from one sheet of the whole cube.

ALTER TABLE drafts ADD COLUMN recipe jsonb CHECK (jsonb_typeof(recipe) = 'object');
