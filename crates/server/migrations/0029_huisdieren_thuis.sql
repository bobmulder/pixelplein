-- Een huisdier kan in een plek van zijn baas wonen: daar loopt het rond,
-- ook als de baas er niet is. Wordt de plek weggegooid, dan is het dier
-- gewoon weer thuis.
ALTER TABLE huisdieren ADD COLUMN plek INTEGER REFERENCES rooms(id) ON DELETE SET NULL;
ALTER TABLE huisdieren ADD COLUMN plek_x INTEGER NOT NULL DEFAULT 0;
ALTER TABLE huisdieren ADD COLUMN plek_y INTEGER NOT NULL DEFAULT 0;
CREATE INDEX huisdieren_plek ON huisdieren (plek);
