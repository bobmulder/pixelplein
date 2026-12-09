-- Pluimen: een speler geeft een ander een pluim, hoogstens drie per dag
-- en één per ontvanger per dag (dag = dagen sinds 1970-01-01, UTC). De
-- Knoop die de ontvanger ervoor krijgt, staat zoals altijd in
-- transactions (reden 'pluim:gekregen').
--
-- Als de gever zijn account weggooit, blijft de pluim bij de ontvanger
-- staan (giver_id wordt leeg); zo verandert het totaal op het kaartje niet.
CREATE TABLE pluimen (
    id INTEGER PRIMARY KEY,
    giver_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    receiver_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE UNIQUE INDEX pluimen_once ON pluimen(giver_id, day, receiver_id);
CREATE INDEX pluimen_by_receiver ON pluimen(receiver_id);
