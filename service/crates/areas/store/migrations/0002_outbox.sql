-- What moderation's check writes down about a store's page goes into the area's outbox, so
-- it commits with the page or not at all, and the relay delivers it.

SELECT kernel.install_outbox();
