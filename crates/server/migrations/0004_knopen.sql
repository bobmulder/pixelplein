-- Knopen, the daily bonus and the audit of every change (design 3.8,
-- milestone M10). A balance can never go below zero.
ALTER TABLE users ADD COLUMN knopen INTEGER NOT NULL DEFAULT 0 CHECK (knopen >= 0);

-- Day (days since 1970-01-01, UTC) of the last daily bonus.
ALTER TABLE users ADD COLUMN bonus_day INTEGER;

CREATE TABLE transactions (
    id INTEGER PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    delta INTEGER NOT NULL,
    reason TEXT NOT NULL,
    -- The client's name for a purchase: the same key is never charged twice.
    purchase_key INTEGER,
    item_id INTEGER,
    created_at INTEGER NOT NULL
);

CREATE INDEX transactions_by_user ON transactions(user_id);
CREATE UNIQUE INDEX transactions_by_purchase ON transactions(user_id, purchase_key)
    WHERE purchase_key IS NOT NULL;

CREATE INDEX items_by_owner ON items(owner_id) WHERE room_id IS NULL;

-- Accounts from before the Markt get the same start as new ones.
INSERT INTO transactions (user_id, delta, reason, created_at)
    SELECT id, 200, 'welkom', strftime('%s', 'now') FROM users;
UPDATE users SET knopen = 200;
