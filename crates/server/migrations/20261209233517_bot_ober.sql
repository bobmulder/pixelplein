-- Een bot die ober is, brengt snacks als je erom vraagt (flag bot_ober).
ALTER TABLE bots ADD COLUMN ober INTEGER NOT NULL DEFAULT 0;
