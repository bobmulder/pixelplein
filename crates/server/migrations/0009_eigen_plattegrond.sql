-- A floor plan the owner drew themselves, in the text format of
-- pixelplein-world. NULL: the plan of layout_key.
ALTER TABLE rooms ADD COLUMN layout_text TEXT;
