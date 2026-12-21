-- Aufräumen nach Alter (store/events.rs, prune_events) ohne die ganze Tabelle zu lesen.
CREATE INDEX events_at ON events (at);
