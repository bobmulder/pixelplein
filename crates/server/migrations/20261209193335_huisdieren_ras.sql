-- Het ras van een huisdier; 0 is het gewone ras van de soort.
ALTER TABLE huisdieren ADD COLUMN ras INTEGER NOT NULL DEFAULT 0;
