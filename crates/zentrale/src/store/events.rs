//! The activity feed. It stays bounded: an entry's text is cut to [`MAX_TEXT_CHARS`], and every
//! [`PRUNE_EVERY`] entries everything older than [`MAX_AGE_SECS`] or beyond the newest
//! [`MAX_EVENTS`] goes, so neither time nor a paired device can fill the server's disk.

use serde::Serialize;
use sqlx::FromRow;

use super::{Result, Store};

/// So viele Einträge bleiben höchstens; die Oberfläche liest ohnehin nur die neuesten 500.
pub const MAX_EVENTS: i64 = 50_000;
/// Älteres geht beim Aufräumen: ein Jahr.
pub const MAX_AGE_SECS: i64 = 365 * 24 * 60 * 60;
/// Länger wird kein Text gespeichert, gezählt in Zeichen.
pub const MAX_TEXT_CHARS: usize = 1_000;
/// Aufgeräumt wird bei jedem so vielten Eintrag, nicht bei jedem.
const PRUNE_EVERY: i64 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: i64,
    pub at: i64,
    pub device_id: Option<String>,
    pub folder_id: Option<String>,
    pub kind: String,
    pub text: String,
    /// The API token that changed the configuration; `None` for the browser and other events.
    pub token: Option<String>,
}

/// A change of the configuration for the feed ([`crate::audit`]).
#[derive(Debug, Clone, Copy)]
pub struct ChangeEntry<'a> {
    pub kind: &'a str,
    pub device: Option<&'a str>,
    pub folder: Option<&'a str>,
    pub text: &'a str,
}

impl<'a> ChangeEntry<'a> {
    pub fn new(kind: &'a str, text: &'a str) -> Self {
        Self {
            kind,
            device: None,
            folder: None,
            text,
        }
    }
}

impl Store {
    pub async fn add_event(
        &self,
        at: i64,
        device_id: Option<&str>,
        folder_id: Option<&str>,
        kind: &str,
        text: &str,
    ) -> Result<()> {
        let entry = ChangeEntry {
            kind,
            device: device_id,
            folder: folder_id,
            text,
        };
        self.add_change(at, None, entry).await
    }

    /// Like [`Self::add_event`], with the API token it was made with.
    pub async fn add_change(
        &self,
        at: i64,
        token: Option<&str>,
        entry: ChangeEntry<'_>,
    ) -> Result<()> {
        let id = sqlx::query(
            "INSERT INTO events (at, device_id, folder_id, kind, text, token) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(at)
        .bind(entry.device)
        .bind(entry.folder)
        .bind(entry.kind)
        .bind(shortened(entry.text))
        .bind(token)
        .execute(&self.writer)
        .await?
        .last_insert_rowid();
        if id % PRUNE_EVERY == 0 {
            self.prune_events(at).await?;
        }
        Ok(())
    }

    /// Löscht, was vor `now - MAX_AGE_SECS` liegt oder über die neuesten [`MAX_EVENTS`] hinausgeht.
    pub async fn prune_events(&self, now: i64) -> Result<()> {
        sqlx::query(
            "DELETE FROM events WHERE at < ? \
             OR id <= (SELECT id FROM events ORDER BY id DESC LIMIT 1 OFFSET ?)",
        )
        .bind(now - MAX_AGE_SECS)
        .bind(MAX_EVENTS)
        .execute(&self.writer)
        .await?;
        Ok(())
    }

    /// The newest events first.
    pub async fn events(&self, limit: u32) -> Result<Vec<Event>> {
        Ok(sqlx::query_as(
            "SELECT id, at, device_id, folder_id, kind, text, token FROM events \
             ORDER BY id DESC LIMIT ?",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}

/// Der Text, auf [`MAX_TEXT_CHARS`] Zeichen gekürzt, mit `…` am Ende, wenn etwas fehlt.
pub(crate) fn shortened(text: &str) -> std::borrow::Cow<'_, str> {
    match text.char_indices().nth(MAX_TEXT_CHARS) {
        None => text.into(),
        Some((cut, _)) => format!("{}…", &text[..cut]).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_at_a_character_boundary() {
        assert_eq!(shortened("kurz"), "kurz");
        let exact = "x".repeat(MAX_TEXT_CHARS);
        assert_eq!(shortened(&exact), exact);
        let umlauts = "ä".repeat(MAX_TEXT_CHARS + 5);
        let cut = shortened(&umlauts);
        assert_eq!(cut.chars().count(), MAX_TEXT_CHARS + 1);
        assert!(cut.ends_with("ä…"));
    }

    async fn store() -> (Store, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("stellwerk.db")).await.unwrap();
        (store, dir)
    }

    async fn count(store: &Store) -> i64 {
        sqlx::query_scalar("SELECT COUNT(*) FROM events")
            .fetch_one(&store.pool)
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn pruning_drops_what_is_older_than_a_year() {
        let (store, _dir) = store().await;
        let now = 1_800_000_000;
        store
            .add_event(now - MAX_AGE_SECS - 1, None, None, "online", "")
            .await
            .unwrap();
        store
            .add_event(now - MAX_AGE_SECS, None, None, "online", "")
            .await
            .unwrap();
        store
            .add_event(now, None, None, "offline", "")
            .await
            .unwrap();
        store.prune_events(now).await.unwrap();
        let left = store.events(10).await.unwrap();
        assert_eq!(
            left.iter().map(|e| e.at).collect::<Vec<_>>(),
            [now, now - MAX_AGE_SECS]
        );
    }

    #[tokio::test]
    async fn pruning_keeps_only_the_newest_entries() {
        let (store, _dir) = store().await;
        let now = 1_800_000_000;
        let total = MAX_EVENTS + 7;
        // Schneller als einzeln über add_event, das bei jedem hundertsten Eintrag aufräumt.
        sqlx::query(
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?) \
             INSERT INTO events (at, kind, text) SELECT ?, 'online', i FROM n",
        )
        .bind(total)
        .bind(now)
        .execute(&store.writer)
        .await
        .unwrap();
        store.prune_events(now).await.unwrap();
        assert_eq!(count(&store).await, MAX_EVENTS);
        let newest = store.events(1).await.unwrap();
        assert_eq!(newest[0].text, total.to_string());
        let oldest: String = sqlx::query_scalar("SELECT text FROM events ORDER BY id LIMIT 1")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(oldest, "8");
    }

    #[tokio::test]
    async fn adding_entries_prunes_by_itself() {
        let (store, _dir) = store().await;
        let now = 1_800_000_000;
        for _ in 0..PRUNE_EVERY - 1 {
            store
                .add_event(now - MAX_AGE_SECS - 10, None, None, "online", "")
                .await
                .unwrap();
        }
        assert_eq!(count(&store).await, PRUNE_EVERY - 1);
        store
            .add_event(now, None, None, "offline", "")
            .await
            .unwrap();
        assert_eq!(count(&store).await, 1);
    }

    #[tokio::test]
    async fn a_stored_text_is_shortened() {
        let (store, _dir) = store().await;
        let long = "e".repeat(MAX_TEXT_CHARS * 3);
        store
            .add_event(1, None, None, "error", &long)
            .await
            .unwrap();
        let stored = &store.events(1).await.unwrap()[0].text;
        assert_eq!(stored.chars().count(), MAX_TEXT_CHARS + 1);
    }
}
