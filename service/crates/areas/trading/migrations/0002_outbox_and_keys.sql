-- What the area tells others commits with the write that caused it: a notice to the other
-- side of a trade, and what moderation's check wrote down about a note, go into the area's
-- outbox, which the relay delivers. And each write a client may send again keeps its first
-- result under the client's key (ADR 0044).

SELECT kernel.install_outbox();
SELECT kernel.install_idempotency();
