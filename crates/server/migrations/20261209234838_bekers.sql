-- Bekers met een opschrift: de tekst die iemand er één keer op
-- graveerde, wie dat deed en wanneer. Gaat de beker weg, dan ook het
-- opschrift; ruil je hem, dan gaat het mee.
CREATE TABLE bekers (
    item_id INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    tekst TEXT NOT NULL,
    door_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    door TEXT NOT NULL,
    op INTEGER NOT NULL
);
