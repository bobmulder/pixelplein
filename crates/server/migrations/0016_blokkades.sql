-- Blokkeren: user_id heeft blocked_id geblokkeerd.
CREATE TABLE blocks (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    blocked_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    since INTEGER NOT NULL,
    PRIMARY KEY (user_id, blocked_id)
) WITHOUT ROWID;

-- "Wie heeft mij geblokkeerd?" bij een verzoek.
CREATE INDEX blocks_blocked ON blocks(blocked_id, user_id);
