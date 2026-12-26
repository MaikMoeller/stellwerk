//! Folders and shares: the rows and columns of the matrix.

use std::collections::{HashMap, HashSet};

use rand::RngExt;
use serde::Deserialize;
use sqlx::{FromRow, Sqlite, Transaction};
use stellwerk_protocol::{FolderMode, Versioning};

use super::{Result, Store, StoreError, bump, new_id, patterns};
use crate::model::{DEFAULT_HUB_VERSIONING, Folder, Share, mode_from_str, mode_to_str};
use crate::share_paths::refusal;

/// One cell of the matrix as the UI sends it: `mode: None` is "off". `path` is only needed
/// to change it; a new share without one gets [`default_path`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareChange {
    pub folder_id: String,
    pub device_id: String,
    pub mode: Option<FolderMode>,
    #[serde(default)]
    pub path: Option<String>,
}

/// What `PATCH /api/folders/{id}` may change; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderUpdate {
    pub label: Option<String>,
    pub ignore_patterns: Option<Vec<String>>,
    /// How long the hub keeps versions; `Staggered` needs at least one day, since Syncthing
    /// reads a maximum age of 0 as "forever" (lib/versioner/staggered.go, `lastIntv.end > 0`).
    pub versioning: Option<Versioning>,
}

#[derive(FromRow)]
struct FolderRow {
    id: String,
    label: String,
    syncthing_folder_id: String,
    versioning: String,
    ignore_patterns: String,
    created_at: i64,
}

#[derive(FromRow)]
struct ShareRow {
    folder_id: String,
    device_id: String,
    mode: String,
    path: String,
}

impl From<FolderRow> for Folder {
    fn from(row: FolderRow) -> Self {
        let versioning = serde_json::from_str(&row.versioning).unwrap_or_else(|err| {
            tracing::error!(folder = row.id, value = row.versioning, %err,
                "versioning in the database is unreadable, using the default");
            DEFAULT_HUB_VERSIONING
        });
        Self {
            id: row.id,
            label: row.label,
            syncthing_folder_id: row.syncthing_folder_id,
            versioning,
            ignore_patterns: row.ignore_patterns.lines().map(str::to_string).collect(),
            created_at: row.created_at,
        }
    }
}

pub(super) async fn all(tx: &mut Transaction<'_, Sqlite>) -> Result<(Vec<Folder>, Vec<Share>)> {
    let folders: Vec<FolderRow> = sqlx::query_as(
        "SELECT id, label, syncthing_folder_id, versioning, ignore_patterns, created_at \
         FROM folders ORDER BY label COLLATE NOCASE, id",
    )
    .fetch_all(&mut **tx)
    .await?;
    let shares: Vec<ShareRow> = sqlx::query_as(
        "SELECT folder_id, device_id, mode, path FROM shares ORDER BY folder_id, device_id",
    )
    .fetch_all(&mut **tx)
    .await?;
    let shares = shares
        .into_iter()
        .filter_map(|row| {
            let mode = mode_from_str(&row.mode);
            if mode.is_none() {
                tracing::error!(
                    folder = row.folder_id,
                    device = row.device_id,
                    mode = row.mode,
                    "a share in the database has an unknown mode and is left out"
                );
            }
            Some(Share {
                mode: mode?,
                folder_id: row.folder_id,
                device_id: row.device_id,
                path: row.path,
            })
        })
        .collect();
    Ok((folders.into_iter().map(Folder::from).collect(), shares))
}

/// Where a folder lands on a device unless the admin says otherwise; Syncthing expands `~`. A
/// directory name on every system: Windows refuses some characters, dots and spaces at the end and
/// the names of its devices, also with an extension. The UI shows the same path in advance
/// (`defaultPath` in web/src/lib/paths.ts).
pub fn default_path(label: &str) -> String {
    let forbidden = |c: char| c.is_control() || r#"/\:*?"<>|"#.contains(c);
    let name = label.trim().replace(forbidden, "-");
    let name = name.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_uppercase();
    let numbered = |device: &str| {
        let number = stem.strip_prefix(device).unwrap_or_default();
        matches!(number, "¹" | "²" | "³") || matches!(number.as_bytes(), [b'1'..=b'9'])
    };
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT");
    match name {
        "" => "~/Stellwerk/folder".to_string(),
        _ if reserved => format!("~/Stellwerk/_{name}"),
        _ => format!("~/Stellwerk/{name}"),
    }
}

/// Longer names fit neither the matrix nor, as a directory, most file systems (255 bytes). The UI
/// stops at the same length (`MAX_LABEL` in web/src/lib/folder-list.ts).
const MAX_LABEL_CHARS: usize = 100;

fn valid_label(label: &str) -> Result<&str> {
    let label = label.trim();
    if label.is_empty() {
        return Err(StoreError::Invalid("a folder needs a name".into()));
    }
    if label.chars().count() > MAX_LABEL_CHARS {
        return Err(StoreError::Invalid(format!(
            "a folder's name has at most {MAX_LABEL_CHARS} characters"
        )));
    }
    Ok(label)
}

/// Two folders of the same name cannot be told apart in the matrix. Folders that already share one
/// stay as they are; `own` is the folder being renamed, empty for a new one.
async fn ensure_free(tx: &mut Transaction<'_, Sqlite>, label: &str, own: &str) -> Result<()> {
    let labels: Vec<(String,)> = sqlx::query_as("SELECT label FROM folders WHERE id <> ?")
        .bind(own)
        .fetch_all(&mut **tx)
        .await?;
    // Not `COLLATE NOCASE`: that knows only ASCII.
    let wanted = label.to_lowercase();
    if labels.iter().any(|(l,)| l.to_lowercase() == wanted) {
        return Err(StoreError::Invalid(
            "there is already a folder with this name".into(),
        ));
    }
    Ok(())
}

/// The name to give the folder `id`, `None` if it has it already: a name from before these rules
/// may be sent along with other changes.
async fn new_label<'a>(
    tx: &mut Transaction<'_, Sqlite>,
    label: &'a str,
    id: &str,
) -> Result<Option<&'a str>> {
    let current: Option<(String,)> = sqlx::query_as("SELECT label FROM folders WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut **tx)
        .await?;
    if current.is_some_and(|(current,)| current == label.trim()) {
        return Ok(None);
    }
    let label = valid_label(label)?;
    ensure_free(tx, label, id).await?;
    Ok(Some(label))
}

/// A Syncthing-style folder ID such as `k3j9x-2mwqa`, unique enough per installation.
fn syncthing_folder_id() -> String {
    const CHARS: &[u8] = b"abcdefghijkmnopqrstuvwxyz23456789";
    let mut rng = rand::rng();
    let mut part = || -> String {
        (0..5)
            .map(|_| char::from(CHARS[rng.random_range(0..CHARS.len())]))
            .collect()
    };
    format!("{}-{}", part(), part())
}

fn versioning_json(versioning: Versioning) -> String {
    serde_json::to_string(&versioning).unwrap_or_default()
}

/// What a draft did: the revision after it, and those of its changes that made a difference.
#[derive(Debug)]
pub struct Applied {
    pub revision: u64,
    pub changed: Vec<ShareChange>,
}

impl Store {
    pub async fn create_folder(&self, label: &str, now: i64) -> Result<Folder> {
        let label = valid_label(label)?;
        let folder = Folder {
            id: new_id(),
            label: label.to_string(),
            syncthing_folder_id: syncthing_folder_id(),
            versioning: DEFAULT_HUB_VERSIONING,
            ignore_patterns: Vec::new(),
            created_at: now,
        };
        let mut tx = self.write().await?;
        ensure_free(&mut tx, label, "").await?;
        sqlx::query(
            "INSERT INTO folders (id, label, syncthing_folder_id, versioning, created_at) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&folder.id)
        .bind(&folder.label)
        .bind(&folder.syncthing_folder_id)
        .bind(versioning_json(folder.versioning))
        .bind(folder.created_at)
        .execute(&mut *tx)
        .await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(folder)
    }

    /// Renames, sets the ignore patterns and/or the hub's versioning.
    pub async fn update_folder(&self, id: &str, update: &FolderUpdate) -> Result<()> {
        if update.versioning == Some(Versioning::Staggered { max_age_days: 0 }) {
            return Err(StoreError::Invalid(
                "versions need to be kept at least one day".into(),
            ));
        }
        let patterns = update.ignore_patterns.as_deref().map(patterns::joined);
        let mut tx = self.write().await?;
        if let Some(lines) = &patterns {
            patterns::refuse_outside_includes(&mut tx, lines, id).await?;
        }
        let label = match &update.label {
            Some(label) => new_label(&mut tx, label, id).await?,
            None => None,
        };
        let found = sqlx::query(
            "UPDATE folders SET label = COALESCE(?, label), \
             ignore_patterns = COALESCE(?, ignore_patterns), \
             versioning = COALESCE(?, versioning) WHERE id = ?",
        )
        .bind(label)
        .bind(patterns)
        .bind(update.versioning.map(versioning_json))
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if found.rows_affected() == 0 {
            return Err(StoreError::NotFound("folder"));
        }
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Stops the folder everywhere; the files on the devices and the hub stay.
    pub async fn delete_folder(&self, id: &str) -> Result<()> {
        let mut tx = self.write().await?;
        let deleted = sqlx::query("DELETE FROM folders WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(StoreError::NotFound("folder"));
        }
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Applies a draft from the matrix as one new revision; nothing changes when the draft
    /// changes nothing. Refused as a whole when two folders would share a directory on a device
    /// or a path is relative ([`refusal`]).
    pub async fn apply_shares(&self, changes: &[ShareChange]) -> Result<Applied> {
        let mut tx = self.write().await?;
        let (folders, before) = all(&mut tx).await?;
        let labels: HashMap<&str, &str> = folders
            .iter()
            .map(|f| (f.id.as_str(), f.label.as_str()))
            .collect();
        let current: HashMap<(&str, &str), &Share> = before
            .iter()
            .map(|s| ((s.folder_id.as_str(), s.device_id.as_str()), s))
            .collect();
        let mut seen = HashSet::new();
        let mut changed = Vec::new();
        for change in changes {
            if !seen.insert((&change.folder_id, &change.device_id)) {
                return Err(StoreError::Invalid(format!(
                    "folder {} and device {} appear twice",
                    change.folder_id, change.device_id
                )));
            }
            let current = current.get(&(change.folder_id.as_str(), change.device_id.as_str()));
            let label = labels.get(change.folder_id.as_str()).copied();
            if apply_share(&mut tx, change, current.copied(), label).await? {
                changed.push(change.clone());
            }
        }
        let revision = if !changed.is_empty() {
            // Only the finished draft counts: two folders may swap their paths in it.
            let (_, after) = all(&mut tx).await?;
            let devices = super::devices::all(&mut *tx).await?;
            if let Some(reason) = refusal(&devices, &folders, &before, &after) {
                return Err(StoreError::Invalid(reason));
            }
            bump(&mut tx).await?
        } else {
            super::revision(&mut tx).await?
        };
        tx.commit().await?;
        Ok(Applied { revision, changed })
    }
}

/// Stores one change of a draft; `current` is the share before it, `label` its folder's name.
/// Returns whether the share actually changed.
async fn apply_share(
    tx: &mut Transaction<'_, Sqlite>,
    change: &ShareChange,
    current: Option<&Share>,
    label: Option<&str>,
) -> Result<bool> {
    let Some(mode) = change.mode else {
        let deleted = sqlx::query("DELETE FROM shares WHERE folder_id = ? AND device_id = ?")
            .bind(&change.folder_id)
            .bind(&change.device_id)
            .execute(&mut **tx)
            .await?;
        return Ok(deleted.rows_affected() > 0);
    };

    let path = match (&change.path, current) {
        (Some(path), _) if !path.trim().is_empty() => path.trim().to_string(),
        (_, Some(current)) => current.path.clone(),
        (_, None) => default_path(label.ok_or(StoreError::NotFound("folder"))?),
    };
    if current.is_some_and(|c| c.mode == mode && c.path == path) {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO shares (folder_id, device_id, mode, path) VALUES (?, ?, ?, ?) \
         ON CONFLICT (folder_id, device_id) DO UPDATE SET mode = excluded.mode, path = excluded.path",
    )
    .bind(&change.folder_id)
    .bind(&change.device_id)
    .bind(mode_to_str(mode))
    .bind(&path)
    .execute(&mut **tx)
    .await
    .map_err(|err| match err {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => {
            StoreError::NotFound("folder or device")
        }
        other => StoreError::Db(other),
    })?;
    Ok(true)
}

#[cfg(test)]
#[path = "folders_tests.rs"]
mod tests;
