-- Tekeningen op whiteboards: one drawing per item, in the wire form of
-- pixelplein_protocol::tekening::Drawing. It stays with the item, also in
-- the rugzak; it goes when the item goes.
CREATE TABLE drawings (
    item_id INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    pixels TEXT NOT NULL,
    drawn_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
    updated_at INTEGER NOT NULL
);
