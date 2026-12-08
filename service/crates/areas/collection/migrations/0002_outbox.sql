-- A synced row's change goes into the area's outbox with the write, and the relay delivers
-- it to whatever acts on it (ADR 0045).

SELECT kernel.install_outbox();
