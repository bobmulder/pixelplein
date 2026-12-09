-- Behang, vloerpatronen en uitzichten (FEATURES 3.8). Een plek heeft per
-- soort een nummer uit pixelplein_protocol::patroon; 0 is gratis.
ALTER TABLE rooms ADD COLUMN wall_pattern INTEGER NOT NULL DEFAULT 0;
ALTER TABLE rooms ADD COLUMN floor_pattern INTEGER NOT NULL DEFAULT 0;
ALTER TABLE rooms ADD COLUMN view INTEGER NOT NULL DEFAULT 0;

-- Welke patronen een speler op de Markt kocht, met hun sleutel zoals
-- 'behang:strepen'. Eenmaal gekocht kiest de speler ze voor al zijn plekken.
CREATE TABLE patronen (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    patroon TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, patroon)
) WITHOUT ROWID;
