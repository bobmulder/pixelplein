-- Bots: de naam en zinnen van de bot bij een laadpaal (een item). Gaat
-- het item weg, dan ook de bot; ruil je de laadpaal, dan gaat de bot mee.
-- zinnen is een JSON-lijst van teksten.
CREATE TABLE bots (
    item_id INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    naam TEXT NOT NULL,
    zinnen TEXT NOT NULL,
    rondlopen INTEGER NOT NULL,
    groeten INTEGER NOT NULL
);
