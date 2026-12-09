-- Het woordfilter aanpassen zonder uitrol (beheerpaneel). Een regel is
-- een genormaliseerd woord, of een begin met `*` erachter.
--   erbij:    bovenop de vaste lijst
--   uit:      een regel van de vaste lijst die niet meer geldt
--   voorstel: voorgesteld (door de AI-moderator), nog niet aan
CREATE TABLE filterwoorden (
    regel TEXT PRIMARY KEY NOT NULL,
    soort TEXT NOT NULL CHECK (soort IN ('erbij', 'uit', 'voorstel')),
    reden TEXT NOT NULL DEFAULT '',
    door TEXT NOT NULL DEFAULT '',
    at INTEGER NOT NULL
);
