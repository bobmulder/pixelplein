-- Feature flags (zie pixelplein_protocol::flags): de stand van elke flag
-- die een beheerder ooit zette. Een flag die hier niet staat, heeft zijn
-- standaard uit de code. Onbekende namen (van een flag die weer weg is)
-- slaat de server over.
CREATE TABLE flags (
    name TEXT PRIMARY KEY,
    -- aan, uit of beheerders.
    stand TEXT NOT NULL,
    -- Wie hem het laatst zette, op naam zoals die toen was; leeg als de
    -- server het zelf deed (vanaf de opdrachtregel).
    set_by TEXT NOT NULL DEFAULT '',
    set_at INTEGER NOT NULL
) WITHOUT ROWID;
