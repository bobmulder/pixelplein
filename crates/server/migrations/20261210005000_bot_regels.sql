-- Regels van een bot (flag bot_blokjes): een JSON-lijst van
-- {"als": {..}, "dan": [..]}.
ALTER TABLE bots ADD COLUMN regels TEXT NOT NULL DEFAULT '[]';
