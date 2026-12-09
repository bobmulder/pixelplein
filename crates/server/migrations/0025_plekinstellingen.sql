-- Sfeer en regels van een plek (sfeerlicht, muren, rand, eigen
-- filterwoorden, stilte, ruilen, door elkaar lopen, wie modereert), als
-- JSON van `RoomOptions`. Leeg ('{}') is alles zoals het altijd was.
ALTER TABLE rooms ADD COLUMN options TEXT NOT NULL DEFAULT '{}';
