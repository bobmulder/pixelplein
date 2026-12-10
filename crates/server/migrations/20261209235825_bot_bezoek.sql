-- Wie er in een plek met een bot binnenkwam, en wanneer (in seconden sinds
-- 1970), voor de portier-bot (flag bot_portier): hij groet vaste gasten
-- anders en vertelt wie mag bouwen wie er langskwam. Net als visits geen
-- verwijzing naar rooms, wel een trigger.
CREATE TABLE bot_bezoek (
    room_id INTEGER NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    laatst INTEGER NOT NULL,
    PRIMARY KEY (room_id, user_id)
) WITHOUT ROWID;

CREATE TRIGGER bot_bezoek_room_gone AFTER DELETE ON rooms
BEGIN
    DELETE FROM bot_bezoek WHERE room_id = OLD.id;
END;
