-- Each member of a store's staff holds the business space's keys sealed to their own
-- account's key pair, one copy per key, which the owner's device seals and nobody else can
-- open. No member shares a key with another. Taking a member off the staff deletes their
-- copies with them and marks the store's key due to be replaced, which the owner's device
-- does by making a new space key and sealing it for each member who stays.
CREATE TABLE staff_keys (
    store_id uuid NOT NULL,
    user_id uuid NOT NULL,
    key_id text NOT NULL CHECK (char_length(key_id) BETWEEN 1 AND 200),
    sealed text NOT NULL CHECK (char_length(sealed) BETWEEN 1 AND 4096),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (store_id, user_id, key_id),
    FOREIGN KEY (store_id, user_id) REFERENCES staff ON DELETE CASCADE
);
SELECT kernel.owned_by_space('staff_keys', 'store_id');
CREATE POLICY member ON staff_keys FOR SELECT TO riffle_store USING (user_id = kernel.acting_user());
CREATE POLICY erasure_of_member ON staff_keys TO riffle_erasure USING (user_id = kernel.acting_user());

ALTER TABLE stores ADD COLUMN rekey_due boolean NOT NULL DEFAULT false;
