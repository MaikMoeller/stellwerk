//! Welche Konfliktkopien schon gemeldet sind: Ordner-ID und Pfad der Kopie, solange es sie gibt.

use std::collections::BTreeSet;

use super::{Result, Store};

/// Ordner-ID und Pfad im Ordner.
pub type InFolder = (String, String);

impl Store {
    pub async fn reported_conflicts(&self) -> Result<BTreeSet<InFolder>> {
        let rows: Vec<InFolder> = sqlx::query_as("SELECT folder_id, path FROM reported_conflicts")
            .fetch_all(&self.pool)
            .await?;
        Ok(rows.into_iter().collect())
    }

    /// Nimmt `added` auf und vergisst `gone`; ein Ordner, den es nicht mehr gibt, zählt nicht.
    pub async fn update_reported_conflicts(
        &self,
        added: &[&InFolder],
        gone: &[&InFolder],
    ) -> Result<()> {
        if added.is_empty() && gone.is_empty() {
            return Ok(());
        }
        let mut tx = self.write().await?;
        sqlx::query(
            "DELETE FROM reported_conflicts WHERE (folder_id, path) IN \
             (SELECT value ->> 0, value ->> 1 FROM json_each(?))",
        )
        .bind(serde_json::json!(gone).to_string())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT OR IGNORE INTO reported_conflicts (folder_id, path) \
             SELECT value ->> 0, value ->> 1 FROM json_each(?) \
             WHERE value ->> 0 IN (SELECT id FROM folders)",
        )
        .bind(serde_json::json!(added).to_string())
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::files;
    use crate::model::Hub;

    /// Eine Datenbank von vor Migration 5 kennt nur den Verlauf. Nach dem Update gilt ein offener
    /// Konflikt daraus nicht als neu, und danach zählen nur noch die Kopien.
    #[tokio::test]
    async fn open_conflicts_from_before_the_update_are_not_new() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("stellwerk.db");
        let store = Store::open(&file).await.unwrap();
        let folder = store.create_folder("Plan", 1).await.unwrap();
        for (folder, original) in [(folder.id.as_str(), "plan.txt"), ("removed", "x.txt")] {
            store
                .add_event(1, None, Some(folder), "conflict", original)
                .await
                .unwrap();
        }
        for undo in [
            "DROP TABLE reported_conflicts",
            "ALTER TABLE devices DROP COLUMN apply_errors",
            "DELETE FROM _sqlx_migrations WHERE version = 5",
        ] {
            sqlx::query(undo).execute(&store.pool).await.unwrap();
        }
        store.pool.close().await;

        let store = Store::open(&file).await.unwrap();
        let hub = Hub {
            syncthing_id: "HUB".into(),
            address: String::new(),
            folders_dir: dir.path().to_string_lossy().into_owned(),
        };
        let root = dir.path().join(&folder.syncthing_folder_id);
        std::fs::create_dir_all(root.join(".stfolder")).unwrap();
        let copy = "plan.sync-conflict-20261221-103000-ABCDEFG.txt";
        std::fs::write(root.join(copy), "copy").unwrap();
        let client = stellwerk_engine::Client::new("http://127.0.0.1:9".parse().unwrap(), "none");
        let app = App::new(store.clone(), hub, client).await.unwrap();
        files::scan(&app).await.unwrap();

        assert_eq!(store.events(10).await.unwrap().len(), 2, "nothing new");
        let reported = store.reported_conflicts().await.unwrap();
        assert_eq!(reported, BTreeSet::from([(folder.id, copy.to_string())]));
    }
}
