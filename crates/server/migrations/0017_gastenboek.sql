-- Het gastenboek van een plek: korte boodschappen van bezoekers. Ze gaan
-- mee weg met de plek en met het account van wie schreef.
CREATE TABLE gastenboek (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    room_id INTEGER NOT NULL REFERENCES rooms(id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    text TEXT NOT NULL,
    at INTEGER NOT NULL
);

CREATE INDEX gastenboek_by_room ON gastenboek(room_id, id);
CREATE INDEX gastenboek_by_user ON gastenboek(user_id, room_id, at);
