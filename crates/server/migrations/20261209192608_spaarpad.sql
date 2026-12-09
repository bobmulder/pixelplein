-- Spaarpaden: hoe vaak een account iets deed dat op een pad telt, per pad
-- (`start` of een seizoen zoals `december-2026`), en welke beloningen het
-- al kreeg. Welke opdrachten en beloningen er op een pad liggen, staat in
-- de code (pixelplein_protocol::spaarpad); de Knopen staan zoals altijd in
-- transactions.
CREATE TABLE spaarpad (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    pad TEXT NOT NULL,
    teller TEXT NOT NULL,
    aantal INTEGER NOT NULL,
    PRIMARY KEY (user_id, pad, teller)
);

CREATE TABLE spaarpad_beloningen (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    pad TEXT NOT NULL,
    punten INTEGER NOT NULL,
    done_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, pad, punten)
);
