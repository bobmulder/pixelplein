-- De kledingkast: welke kledingstukken (in welke kleur) een account heeft
-- aangetrokken en dus mag dragen. Het spul (de paspop) is dan op.
CREATE TABLE kledingkast (
    user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    stuk INTEGER NOT NULL,
    kleur INTEGER NOT NULL DEFAULT 0,
    since INTEGER NOT NULL,
    PRIMARY KEY (user_id, stuk, kleur)
) WITHOUT ROWID;
