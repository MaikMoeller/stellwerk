-- Der Name des API-Tokens, mit dem jemand die Konfiguration geändert hat (audit.rs); NULL heißt im
-- Browser, oder der Eintrag ist keine Änderung der Konfiguration.
ALTER TABLE events ADD COLUMN token TEXT;
