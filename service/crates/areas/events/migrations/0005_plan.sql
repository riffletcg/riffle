-- What an organiser plans for an event: its Swiss rounds, and how many players make the top
-- cut after them. Either may be left unsaid. With both and the results so far, a client tells
-- each player their chances of making the cut.

ALTER TABLE events
    ADD COLUMN swiss_rounds integer CHECK (swiss_rounds > 0),
    ADD COLUMN top_cut integer CHECK (top_cut > 1);
