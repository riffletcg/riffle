-- Trading: a trade one person offers another they share a group with, what each side gives,
-- and its answer. The service holds the agreement only: each side's devices write the trade
-- into their own books once it is accepted, since the service cannot read those books.

SELECT kernel.install_rate_counters();

CREATE TABLE trades (
    trade_id uuid PRIMARY KEY,
    proposer_id uuid NOT NULL,
    counterparty_id uuid NOT NULL,
    state text NOT NULL DEFAULT 'offered' CHECK (state IN ('offered', 'accepted', 'declined', 'withdrawn')),
    note text NOT NULL,
    -- What moderation says of the note: shown, held for the check, or hidden by a decision.
    moderation text NOT NULL CHECK (moderation IN ('shown', 'held', 'hidden')),
    offered_at timestamptz NOT NULL DEFAULT now(),
    answered_at timestamptz,
    CHECK (proposer_id <> counterparty_id)
);
CREATE INDEX ON trades (proposer_id, offered_at);
CREATE INDEX ON trades (counterparty_id, offered_at);
SELECT kernel.owned_by_user('trades', 'proposer_id');
CREATE POLICY offered ON trades FOR SELECT TO riffle_trading
    USING (counterparty_id = kernel.acting_user() AND moderation = 'shown');
CREATE POLICY answered ON trades FOR UPDATE TO riffle_trading
    USING (counterparty_id = kernel.acting_user() AND moderation = 'shown')
    WITH CHECK (counterparty_id = kernel.acting_user());
CREATE POLICY erasure_of_counterparty ON trades TO riffle_erasure USING (counterparty_id = kernel.acting_user());
SELECT kernel.moderated('trades');

-- One thing a side gives: copies of a product, or money.
CREATE TABLE trade_lines (
    trade_id uuid NOT NULL REFERENCES trades ON DELETE CASCADE,
    line integer NOT NULL,
    -- Who gives it.
    side text NOT NULL CHECK (side IN ('proposer', 'counterparty')),
    product_id text,
    qty integer CHECK (qty > 0),
    finish text,
    condition text,
    grade text,
    cash_amount numeric(18, 6) CHECK (cash_amount > 0),
    currency text,
    PRIMARY KEY (trade_id, line),
    -- Copies of a product, with how they are, or money in a currency: one or the other, whole.
    CHECK (num_nonnulls(product_id, qty) IN (0, 2) AND num_nonnulls(cash_amount, currency) IN (0, 2)
           AND num_nonnulls(product_id, cash_amount) = 1
           AND (product_id IS NOT NULL OR num_nonnulls(finish, condition, grade) = 0))
);
SELECT kernel.protect('trade_lines');
GRANT SELECT, INSERT ON trade_lines TO riffle_trading;
CREATE POLICY of_trade ON trade_lines FOR SELECT TO riffle_trading
    USING (EXISTS (SELECT FROM trades t WHERE t.trade_id = trade_lines.trade_id));
CREATE POLICY offering ON trade_lines FOR INSERT TO riffle_trading
    WITH CHECK (EXISTS (SELECT FROM trades t WHERE t.trade_id = trade_lines.trade_id AND t.proposer_id = kernel.acting_user()));
SELECT kernel.erasable('trade_lines', 'EXISTS (SELECT FROM trades t WHERE t.trade_id = trade_lines.trade_id)');
