-- Geräte ohne Agent (Android mit Syncthing-Fork): die Zentrale steuert nur den Hub, das Gerät
-- nimmt Einladungen selbst an. Sie haben keinen Schlüssel; `public_key` trägt dann
-- `syncthing:<Geräte-ID>`, damit die Spalte eindeutig bleibt und kein Agent sich damit meldet.
ALTER TABLE devices ADD COLUMN managed INTEGER NOT NULL DEFAULT 1;
