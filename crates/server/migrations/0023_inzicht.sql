-- Inzicht voor de beheerders (beheerpaneel, stap 1): de chat van alle
-- plekken, gebeurtenissen en elke minuut een meting van de server.

-- Alles wat in een plek gezegd, geroepen, gedacht, omgeroepen of
-- gefluisterd werd. `raw` is de tekst zoals de speler hem typte als het
-- woordfilter er iets uit wegliet (anders NULL). Wie zijn account
-- verwijdert, neemt zijn regels mee. Na 30 dagen gaan regels weg.
CREATE TABLE chat_lines (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    room_id INTEGER NOT NULL,
    room_name TEXT NOT NULL,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_name TEXT NOT NULL,
    mode TEXT NOT NULL,
    target_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    target_name TEXT,
    text TEXT NOT NULL,
    raw TEXT
);

CREATE INDEX chat_lines_by_room ON chat_lines(room_id, id);
CREATE INDEX chat_lines_by_user ON chat_lines(user_id, id);
CREATE INDEX chat_lines_by_target ON chat_lines(target_id, id) WHERE target_id IS NOT NULL;
CREATE INDEX chat_lines_by_at ON chat_lines(at);

-- Gebeurtenissen voor de statistieken: `registreren`, `inloggen`,
-- `bezoek` (een plek in). Een jaar bewaard.
CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    kind TEXT NOT NULL,
    user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
    room_id INTEGER,
    detail TEXT NOT NULL DEFAULT ''
);

CREATE INDEX events_by_kind ON events(kind, at);
CREATE INDEX events_by_user ON events(user_id, at);
CREATE INDEX events_by_at ON events(at);

-- Elke minuut een meting van de server. Een jaar bewaard.
CREATE TABLE metrics (
    at INTEGER PRIMARY KEY,
    -- Spelers met een verbinding.
    online INTEGER NOT NULL,
    -- Plekken die draaien.
    rooms INTEGER NOT NULL,
    -- Chatregels en berichten van clients in deze minuut.
    chat INTEGER NOT NULL,
    messages INTEGER NOT NULL,
    -- Processortijd van de server in promille van één kern.
    cpu_permille INTEGER NOT NULL,
    -- Geheugen van de server en grootte van de database.
    rss_kb INTEGER NOT NULL,
    db_kb INTEGER NOT NULL,
    -- Langste tick van een plek in deze minuut.
    tick_max_us INTEGER NOT NULL,
    -- De drukste plekken: [[id, bezoekers], ...], hoogstens 10.
    busiest TEXT NOT NULL DEFAULT '[]'
);
