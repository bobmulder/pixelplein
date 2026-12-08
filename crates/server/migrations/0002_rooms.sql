-- Players' own Plekken, who may build in them, and the spul in them
-- (design 3.8, milestone M9).
CREATE TABLE rooms (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    layout_key TEXT NOT NULL,
    door_mode TEXT NOT NULL DEFAULT 'open',
    password_hash TEXT,
    max_users INTEGER NOT NULL,
    wall_color INTEGER NOT NULL DEFAULT 0,
    floor_color INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL
);

-- Ids below 100 are for Pixelplein's own Plekken.
INSERT INTO sqlite_sequence (name, seq) VALUES ('rooms', 99);

CREATE INDEX rooms_by_owner ON rooms(owner_id);

CREATE TABLE room_rights (
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (room_id, user_id)
);

-- room_id NULL means the item is in its owner's rugzak (from M10).
CREATE TABLE items (
    id INTEGER PRIMARY KEY,
    def_key TEXT NOT NULL,
    owner_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    room_id INTEGER REFERENCES rooms(id) ON DELETE CASCADE,
    x INTEGER NOT NULL DEFAULT 0,
    y INTEGER NOT NULL DEFAULT 0,
    z INTEGER NOT NULL DEFAULT 0,
    rot INTEGER NOT NULL DEFAULT 0,
    state TEXT
);

CREATE INDEX items_by_room ON items(room_id);
