-- Trefwoorden met hun antwoord voor een bot (flag bot_trefwoorden): een
-- JSON-lijst van {"woord": .., "antwoord": ..}.
ALTER TABLE bots ADD COLUMN antwoorden TEXT NOT NULL DEFAULT '[]';
