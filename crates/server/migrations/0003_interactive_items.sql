-- Interactive spul (design M13). `state` (already there) holds what an
-- item shows, as a number: a lamp on or off, the number on a dice.
-- A teleport plate points to its pair; a deurmat to a plek.
ALTER TABLE items ADD COLUMN link_id INTEGER REFERENCES items(id) ON DELETE SET NULL;
ALTER TABLE items ADD COLUMN target_room INTEGER;
