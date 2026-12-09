-- Favoriete plekken: user_id heeft een ster op de plek room_id gezet. Dat
-- kan ook een plek van Pixelplein zelf zijn (id onder 100), die niet in
-- rooms staat; daarom geen verwijzing naar rooms maar een trigger.
CREATE TABLE favorites (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    room_id INTEGER NOT NULL,
    -- Volgnummer per speler: de laatst gezette ster heeft het hoogste.
    nr INTEGER NOT NULL,
    PRIMARY KEY (user_id, room_id)
) WITHOUT ROWID;

CREATE INDEX favorites_by_room ON favorites(room_id);

-- Een weggegooide plek verdwijnt uit ieders favorieten.
CREATE TRIGGER favorites_room_gone AFTER DELETE ON rooms
BEGIN
    DELETE FROM favorites WHERE room_id = OLD.id;
END;
