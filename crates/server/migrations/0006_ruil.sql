-- Every ruil that went through (milestone M12), for the audit.
CREATE TABLE ruilen (
    id INTEGER PRIMARY KEY,
    a_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    b_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    created_at INTEGER NOT NULL
);

CREATE TABLE ruil_items (
    ruil_id INTEGER NOT NULL REFERENCES ruilen(id) ON DELETE CASCADE,
    item_id INTEGER NOT NULL,
    from_id INTEGER NOT NULL,
    to_id INTEGER NOT NULL
);

CREATE INDEX ruil_items_by_ruil ON ruil_items(ruil_id);
