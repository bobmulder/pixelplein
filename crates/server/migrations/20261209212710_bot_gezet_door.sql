-- Wie de naam en zinnen van een bot gaf: een melding over de bot komt bij
-- die speler terecht. Leeg bij bots van voor deze migratie; dan geldt de
-- eigenaar van de laadpaal.
ALTER TABLE bots ADD COLUMN gezet_door INTEGER REFERENCES users(id) ON DELETE SET NULL;
