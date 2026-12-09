-- Bezoeken: in welke plekken user_id kwam, voor de tabs Net bezocht en
-- Vaak hier van de Plattegrond. Net als bij favorites ook de plekken van
-- Pixelplein zelf (id onder 100), dus een trigger in plaats van een
-- verwijzing naar rooms.
CREATE TABLE visits (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    room_id INTEGER NOT NULL,
    -- Volgnummer per speler: het laatste bezoek heeft het hoogste.
    nr INTEGER NOT NULL,
    -- Hoe vaak de speler er binnenkwam.
    times INTEGER NOT NULL DEFAULT 1,
    PRIMARY KEY (user_id, room_id)
) WITHOUT ROWID;

CREATE INDEX visits_by_room ON visits(room_id);

-- Een weggegooide plek verdwijnt uit ieders bezoeken.
CREATE TRIGGER visits_room_gone AFTER DELETE ON rooms
BEGIN
    DELETE FROM visits WHERE room_id = OLD.id;
END;
