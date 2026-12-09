-- dierenvoer: de voerbak van elke speler. Een dier voeren kost een portie
-- (als de flag dierenvoer aan staat). Weg met het account.
CREATE TABLE dierenvoer (
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    voer TEXT NOT NULL,
    aantal INTEGER NOT NULL DEFAULT 0 CHECK (aantal >= 0),
    PRIMARY KEY (owner_id, voer)
);
