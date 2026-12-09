-- De AI-moderator (beheerpaneel stap 3): sleutels voor het MCP-endpoint,
-- wat de AI deed (om terug te draaien), de wachtrij "Voor een mens" en
-- instellingen zoals pauze en spelregels.
CREATE TABLE ai_sleutels (
    id INTEGER PRIMARY KEY,
    -- SHA-256 van de sleutel, als hex; de sleutel zelf bewaren we niet.
    hash TEXT NOT NULL UNIQUE,
    -- De eerste tekens, om hem in het paneel te herkennen.
    begin TEXT NOT NULL,
    gemaakt_door INTEGER REFERENCES users(id) ON DELETE SET NULL,
    gemaakt_door_naam TEXT NOT NULL,
    at INTEGER NOT NULL,
    laatst_gebruikt INTEGER,
    ingetrokken_at INTEGER
);

CREATE TABLE ai_acties (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    -- waarschuw, demp, ban, melding_afgehandeld, gastenboek_gewist,
    -- filtervoorstel
    actie TEXT NOT NULL,
    doel_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
    doel_naam TEXT NOT NULL DEFAULT '',
    minuten INTEGER,
    -- Tot wanneer een demping of ban loopt (unix seconden).
    tot INTEGER,
    melding_id INTEGER,
    -- Wat erbij hoort: de waarschuwing, het filterwoord, het gewiste bericht.
    detail TEXT NOT NULL DEFAULT '',
    reden TEXT NOT NULL DEFAULT '',
    ongedaan_at INTEGER,
    ongedaan_door TEXT
);

CREATE INDEX ai_acties_at ON ai_acties(at);

CREATE TABLE ai_wachtrij (
    id INTEGER PRIMARY KEY,
    at INTEGER NOT NULL,
    melding_id INTEGER,
    onderwerp TEXT NOT NULL,
    samenvatting TEXT NOT NULL,
    klaar_at INTEGER,
    klaar_door TEXT
);

CREATE TABLE ai_instellingen (
    sleutel TEXT PRIMARY KEY NOT NULL,
    waarde TEXT NOT NULL
);
