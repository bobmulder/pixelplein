-- Accounts only, with an e-mailadres and a confirmed age (no more guests).
--
-- `email` is stored in lower case and is unique. Accounts from before this
-- migration have none yet: the client asks for it after they log in.
-- `email_verified_at` stays empty until Pixelplein sends mail; the table
-- `email_tokens` is ready for the links in those mails (confirming an
-- address, a new password), and holds only a hash of each token.
ALTER TABLE users ADD COLUMN email TEXT COLLATE NOCASE;
ALTER TABLE users ADD COLUMN email_verified_at INTEGER;
-- When the player confirmed being 16 or older (registering asks it).
-- Empty for accounts from before that was asked.
ALTER TABLE users ADD COLUMN age_confirmed_at INTEGER;

CREATE UNIQUE INDEX users_by_email ON users(email) WHERE email IS NOT NULL;

CREATE TABLE email_tokens (
    token_hash TEXT PRIMARY KEY,
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    -- 'bevestigen' (confirm the address) or 'wachtwoord' (choose a new one).
    purpose TEXT NOT NULL,
    -- The address the token was sent to, so a later change voids it.
    email TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);

CREATE INDEX email_tokens_by_user ON email_tokens(user_id);
