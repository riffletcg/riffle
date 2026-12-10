-- Notices arrive as outbox events, at least once. Each delivery remembers the event it came
-- from, and a carried one the subscription that carried it, so an event heard again lists
-- nothing twice and carries again only what failed. Deliveries from before this are given
-- events of their own.
ALTER TABLE deliveries ADD COLUMN event_id uuid NOT NULL DEFAULT gen_random_uuid();
ALTER TABLE deliveries ALTER COLUMN event_id DROP DEFAULT;
ALTER TABLE deliveries ADD COLUMN subscription_id uuid;
CREATE UNIQUE INDEX deliveries_listed_once ON deliveries (event_id) WHERE channel = 'in_app';
CREATE UNIQUE INDEX deliveries_carried_once ON deliveries (event_id, subscription_id)
    WHERE subscription_id IS NOT NULL;

-- The key the service signs Web Push requests with (VAPID), made the first time one is
-- needed. There is one, shared by every copy, because browsers subscribe to its public half.
CREATE TABLE push_key (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    private_key bytea NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
SELECT kernel.shared('push_key', 'SELECT, INSERT');
