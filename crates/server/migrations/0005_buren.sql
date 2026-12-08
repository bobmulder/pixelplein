-- Buren and private messages (milestone M11).

-- Two rows per pair of Buren, one for each side, so "my Buren" is one
-- index lookup.
CREATE TABLE buren (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    buur_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    since INTEGER NOT NULL,
    PRIMARY KEY (user_id, buur_id)
) WITHOUT ROWID;

-- Open requests: from_id asked to_id.
CREATE TABLE buur_requests (
    from_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (from_id, to_id)
) WITHOUT ROWID;

CREATE INDEX buur_requests_to ON buur_requests(to_id);

CREATE TABLE private_messages (
    id INTEGER PRIMARY KEY,
    from_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    to_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    -- 0 while it waits for an offline player.
    delivered INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX private_messages_waiting ON private_messages(to_id) WHERE delivered = 0;
