-- Moderation (design 2.x, milestone M15).

-- Unix seconds until which a beheerder banned the account from
-- Pixelplein; NULL if it is not banned.
ALTER TABLE users ADD COLUMN banned_until INTEGER;

-- Players the owner keeps out of a Plek.
CREATE TABLE room_bans (
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (room_id, user_id)
);

-- Reports of players, for the beheerders. Guests have no row in users,
-- so the ids are not foreign keys and the names are kept as they were.
CREATE TABLE reports (
    id INTEGER PRIMARY KEY,
    reporter_id INTEGER NOT NULL,
    reporter_name TEXT NOT NULL,
    target_id INTEGER NOT NULL,
    target_name TEXT NOT NULL,
    target_guest INTEGER NOT NULL DEFAULT 0,
    room_id INTEGER NOT NULL,
    room_name TEXT NOT NULL,
    reason TEXT NOT NULL,
    -- The last lines of chat in the Plek, one per line.
    chat TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL,
    handled_by INTEGER,
    handled_at INTEGER
);

CREATE INDEX reports_open ON reports(handled_at, id);
