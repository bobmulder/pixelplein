-- Dagopdrachten: welke opdracht een account op welke dag (dagen sinds
-- 1970-01-01, UTC) al haalde. Welke drie het die dag zijn, rekent de
-- server uit; de Knopen staan zoals altijd in transactions.
CREATE TABLE dagopdrachten (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    day INTEGER NOT NULL,
    kind TEXT NOT NULL,
    done_at INTEGER NOT NULL,
    PRIMARY KEY (user_id, day, kind)
);
