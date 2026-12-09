-- Huisdieren: een hond of kat met een kleur en een naam, van één account.
-- Honger rekent de server uit de tijd sinds `gevoerd`; `energie` gold op
-- tijdstip `energie_at` en groeit sindsdien met de tijd. `mee` = 1 voor het
-- dier dat met de baas meeloopt (hoogstens één per account).
CREATE TABLE huisdieren (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    owner_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    soort TEXT NOT NULL,
    kleur INTEGER NOT NULL,
    naam TEXT NOT NULL,
    ervaring INTEGER NOT NULL DEFAULT 0,
    gevoerd INTEGER NOT NULL,
    energie INTEGER NOT NULL DEFAULT 100,
    energie_at INTEGER NOT NULL,
    mee INTEGER NOT NULL DEFAULT 0,
    gekocht INTEGER NOT NULL
);

CREATE INDEX huisdieren_by_owner ON huisdieren(owner_id, id);
