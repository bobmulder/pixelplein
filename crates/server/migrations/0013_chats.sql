-- Kept conversations (chatvenster): how far each player has read the
-- messages of each Vriend, and a quick way to the newest messages of a pair.
CREATE TABLE chat_reads (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    with_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    upto INTEGER NOT NULL,
    PRIMARY KEY (user_id, with_id)
) WITHOUT ROWID;

CREATE INDEX private_messages_from ON private_messages(from_id, to_id, id);
CREATE INDEX private_messages_to ON private_messages(to_id, from_id, id);
