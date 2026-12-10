-- Quizvragen van een bot die spelleider is (flag bot_spelleider): een
-- JSON-lijst van {"vraag": .., "antwoord": ..}.
ALTER TABLE bots ADD COLUMN vragen TEXT NOT NULL DEFAULT '[]';
