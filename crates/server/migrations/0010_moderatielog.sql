-- Logbook of moderation (security): every mute, ban and handled report,
-- by a beheerder, an owner or the server itself (automatic moderation).
-- Names are kept as they were, so the log still reads when an account is
-- gone; the ids are not foreign keys for the same reason.
CREATE TABLE moderation_log (
    id INTEGER PRIMARY KEY,
    created_at INTEGER NOT NULL,
    -- The player it was about; NULL when it was not about one player.
    target_id INTEGER,
    target_name TEXT NOT NULL DEFAULT '',
    -- What happened: demp, ontdemp, wegsturen, ban, ban_overal,
    -- ban_opgeheven, melding_afgehandeld.
    action TEXT NOT NULL,
    -- Why: filter, spam, meldingen for automatic mutes; empty otherwise.
    reason TEXT NOT NULL DEFAULT '',
    minutes INTEGER,
    room_name TEXT NOT NULL DEFAULT '',
    -- Who did it; NULL when the server did it by itself.
    by_id INTEGER,
    by_name TEXT NOT NULL DEFAULT ''
);

CREATE INDEX moderation_log_recent ON moderation_log(created_at);
