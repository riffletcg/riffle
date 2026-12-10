-- The relay reads every publishing area's outbox, this one's among them, so the area keeps
-- one even before it writes an event of its own (ADR 0045).

SELECT kernel.install_outbox();
