-- The guest list of a Plek: players who may always come in, whatever the
-- door, also when the Plek is private. Guests do not build.
CREATE TABLE room_guests (
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (room_id, user_id)
);

CREATE INDEX room_guests_by_user ON room_guests(user_id);
CREATE INDEX room_rights_by_user ON room_rights(user_id);
