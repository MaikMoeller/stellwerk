-- Was die Zentrale schon gemeldet hat, damit es auch nach einem Neustart nicht noch einmal in den
-- Verlauf und an den Webhook geht.

-- Die gemeldeten Fehler, die das Gerät noch hat, als JSON-Liste von Texten (activity.rs).
ALTER TABLE devices ADD COLUMN apply_errors TEXT NOT NULL DEFAULT '[]';

-- Die gemeldeten Konfliktkopien auf dem Hub, solange es sie gibt (store/conflicts.rs).
CREATE TABLE reported_conflicts (
    folder_id TEXT NOT NULL REFERENCES folders (id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    PRIMARY KEY (folder_id, path)
) WITHOUT ROWID;
-- Bisher stand nur im Verlauf, was gemeldet war, und dort nicht die Kopie, sondern ihr Original.
-- Die erste Suche erkennt daran die offenen Konflikte und ersetzt diese Zeilen durch die Kopien.
INSERT INTO reported_conflicts (folder_id, path)
    SELECT DISTINCT folder_id, text FROM events
    WHERE kind = 'conflict' AND folder_id IN (SELECT id FROM folders);
