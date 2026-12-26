//! Devices: enrolling with a one-time code or by approval in the UI, updates on every hello,
//! renaming, blocking; devices without an agent added by their Syncthing ID.

use std::collections::BTreeSet;

use sqlx::{FromRow, Sqlite, SqliteExecutor, Transaction};

use super::{Result, Store, StoreError, bump, new_id, to_u64};
use crate::model::{Device, DeviceKind, unmanaged_key};

/// What an agent reports about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewDevice {
    pub name: String,
    pub kind: DeviceKind,
    pub os: String,
    pub public_key: String,
    pub syncthing_id: String,
    pub agent_version: String,
    pub syncthing_version: String,
}

/// The device a pairing code was used for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enrolled {
    pub device: Device,
    /// `false`: the key was paired before; the code only confirmed it.
    pub new: bool,
}

/// Changes from the UI; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceUpdate {
    pub name: Option<String>,
    pub kind: Option<DeviceKind>,
    pub approved: Option<bool>,
}

#[derive(FromRow)]
struct Row {
    id: String,
    name: String,
    kind: String,
    os: String,
    public_key: String,
    syncthing_id: String,
    agent_version: String,
    syncthing_version: String,
    approved: bool,
    created_at: i64,
    last_seen: Option<i64>,
    applied_rev: Option<i64>,
    managed: bool,
}

impl From<Row> for Device {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            name: row.name,
            kind: DeviceKind::parse(&row.kind),
            os: row.os,
            public_key: row.public_key,
            syncthing_id: row.syncthing_id,
            agent_version: row.agent_version,
            syncthing_version: row.syncthing_version,
            approved: row.approved,
            created_at: row.created_at,
            last_seen: row.last_seen,
            applied_rev: row.applied_rev.map(to_u64),
            managed: row.managed,
        }
    }
}

/// The column list as a literal, so the queries stay literal SQL.
macro_rules! select_devices {
    ($rest:literal) => {
        concat!(
            "SELECT id, name, kind, os, public_key, syncthing_id, agent_version, ",
            "syncthing_version, approved, created_at, last_seen, applied_rev, managed FROM devices ",
            $rest
        )
    };
}

pub(super) async fn all(db: impl SqliteExecutor<'_>) -> Result<Vec<Device>> {
    let rows: Vec<Row> = sqlx::query_as(select_devices!("ORDER BY created_at, id"))
        .fetch_all(db)
        .await?;
    Ok(rows.into_iter().map(Device::from).collect())
}

impl Store {
    pub async fn device(&self, id: &str) -> Result<Device> {
        let row: Option<Row> = sqlx::query_as(select_devices!("WHERE id = ?"))
            .bind(id)
            .fetch_optional(&self.pool)
            .await?;
        row.map(Device::from).ok_or(StoreError::NotFound("device"))
    }

    pub async fn device_by_key(&self, public_key: &str) -> Result<Option<Device>> {
        let row: Option<Row> = sqlx::query_as(select_devices!("WHERE public_key = ?"))
            .bind(public_key)
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(Device::from))
    }

    /// Uses up an unexpired code; `None` when the code is unknown, expired or already used.
    /// An unknown key becomes a new device, a new peer for the hub: new revision. A known key
    /// (`join` again on a paired device, which keeps its key) gets its own device back and the
    /// code is linked to it, so the pairing dialog moves on. A blocked device leaves the code
    /// unused.
    pub async fn enroll(
        &self,
        code_hash: &str,
        device: NewDevice,
        now: i64,
    ) -> Result<Option<Enrolled>> {
        let mut tx = self.write().await?;
        let known: Option<(String, bool)> =
            sqlx::query_as("SELECT id, approved FROM devices WHERE public_key = ?")
                .bind(&device.public_key)
                .fetch_optional(&mut *tx)
                .await?;
        let blocked = known.as_ref().is_some_and(|(_, approved)| !approved);
        if blocked || !take_code(&mut tx, code_hash, now).await? {
            return Ok(None);
        }
        let (id, new) = match known {
            Some((id, _)) => (id, false),
            None => (insert_device(&mut tx, &device, true, now).await?, true),
        };
        sqlx::query("UPDATE enrollments SET device_id = ? WHERE code_hash = ?")
            .bind(&id)
            .bind(code_hash)
            .execute(&mut *tx)
            .await?;
        if new {
            bump(&mut tx).await?;
        }
        tx.commit().await?;
        let device = self.device(&id).await?;
        Ok(Some(Enrolled { device, new }))
    }

    /// Adds a device approved in the UI without a code (LAN pairing).
    pub async fn add_device(&self, device: NewDevice, now: i64) -> Result<Device> {
        let mut tx = self.write().await?;
        let id = insert_device(&mut tx, &device, true, now).await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        self.device(&id).await
    }

    /// Adds a device that runs Syncthing without the agent, known only by its Syncthing ID
    /// (an Android phone with Syncthing-Fork). The hub gets it as a peer: new revision.
    pub async fn add_unmanaged(&self, syncthing_id: &str, name: &str, now: i64) -> Result<Device> {
        let device = NewDevice {
            name: name.to_string(),
            kind: DeviceKind::Phone,
            os: "android".into(),
            public_key: unmanaged_key(syncthing_id),
            syncthing_id: syncthing_id.to_string(),
            agent_version: String::new(),
            syncthing_version: String::new(),
        };
        let mut tx = self.write().await?;
        let known: Option<(String,)> =
            sqlx::query_as("SELECT name FROM devices WHERE syncthing_id = ?")
                .bind(syncthing_id)
                .fetch_optional(&mut *tx)
                .await?;
        if let Some((name,)) = known {
            return Err(StoreError::Invalid(format!(
                "this Syncthing device ID already belongs to the device \"{name}\""
            )));
        }
        let id = insert_device(&mut tx, &device, false, now).await?;
        bump(&mut tx).await?;
        tx.commit().await?;
        self.device(&id).await
    }

    /// Records what an agent reported on connecting. A new Syncthing ID (fresh Syncthing home)
    /// changes the hub's peers: new revision. Returns whether the revision was raised. Refuses
    /// a Syncthing ID that belongs to another device.
    pub async fn device_seen(&self, id: &str, report: &NewDevice, now: i64) -> Result<bool> {
        let mut tx = self.write().await?;
        let (old_id,): (String,) = sqlx::query_as("SELECT syncthing_id FROM devices WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(StoreError::NotFound("device"))?;
        refuse_taken_syncthing_id(&mut tx, &report.syncthing_id, Some(id)).await?;
        sqlx::query(
            "UPDATE devices SET os = ?, syncthing_id = ?, agent_version = ?, \
             syncthing_version = ?, last_seen = ? WHERE id = ?",
        )
        .bind(&report.os)
        .bind(&report.syncthing_id)
        .bind(&report.agent_version)
        .bind(&report.syncthing_version)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        let changed = old_id != report.syncthing_id;
        if changed {
            bump(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(changed)
    }

    pub async fn touch_device(&self, id: &str, now: i64) -> Result<()> {
        sqlx::query("UPDATE devices SET last_seen = ? WHERE id = ?")
            .bind(now)
            .bind(id)
            .execute(&self.writer)
            .await?;
        Ok(())
    }

    /// Wie [`Self::touch_device`] für alle `ids`, in einer Anweisung.
    pub async fn touch_devices(&self, ids: &[String], now: i64) -> Result<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let ids = serde_json::Value::from(ids).to_string();
        sqlx::query(
            "UPDATE devices SET last_seen = ? WHERE id IN (SELECT value FROM json_each(?))",
        )
        .bind(now)
        .bind(ids)
        .execute(&self.writer)
        .await?;
        Ok(())
    }

    pub async fn set_applied(&self, id: &str, revision: u64, now: i64) -> Result<()> {
        sqlx::query("UPDATE devices SET applied_rev = ?, last_seen = ? WHERE id = ?")
            .bind(i64::try_from(revision).unwrap_or(i64::MAX))
            .bind(now)
            .bind(id)
            .execute(&self.writer)
            .await?;
        Ok(())
    }

    /// Ersetzt die gemeldeten Fehler des Geräts durch das, was `update` aus den bisherigen macht,
    /// und gibt zurück, was dabei neu ist.
    pub async fn update_apply_errors(
        &self,
        id: &str,
        update: impl FnOnce(&BTreeSet<String>) -> Vec<String>,
    ) -> Result<Vec<String>> {
        let mut tx = self.write().await?;
        let (before,): (String,) = sqlx::query_as("SELECT apply_errors FROM devices WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(StoreError::NotFound("device"))?;
        // Unlesbares gilt als keine Fehler: Dann wird höchstens einer noch einmal gemeldet.
        let before = serde_json::from_str(&before).unwrap_or_default();
        let after = update(&before);
        sqlx::query("UPDATE devices SET apply_errors = ? WHERE id = ?")
            .bind(serde_json::Value::from(after.as_slice()).to_string())
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(after
            .into_iter()
            .filter(|text| !before.contains(text))
            .collect())
    }

    /// Renames, changes the icon or blocks/unblocks. Only blocking is a new revision: the name is
    /// also in the hub's Syncthing, where nobody sees it, and gets there with the next one. A new
    /// revision for it would have every device that is offline wait for an update.
    pub async fn update_device(&self, id: &str, update: &DeviceUpdate) -> Result<Device> {
        let mut tx = self.write().await?;
        let found = sqlx::query(
            "UPDATE devices SET name = COALESCE(?, name), kind = COALESCE(?, kind), \
             approved = COALESCE(?, approved) WHERE id = ?",
        )
        .bind(update.name.as_deref())
        .bind(update.kind.map(DeviceKind::as_str))
        .bind(update.approved)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        if found.rows_affected() == 0 {
            return Err(StoreError::NotFound("device"));
        }
        if update.approved.is_some() {
            bump(&mut tx).await?;
        }
        tx.commit().await?;
        self.device(id).await
    }

    /// Removes the device and its shares; its files stay where they are.
    pub async fn delete_device(&self, id: &str) -> Result<()> {
        let mut tx = self.write().await?;
        let deleted = sqlx::query("DELETE FROM devices WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        if deleted.rows_affected() == 0 {
            return Err(StoreError::NotFound("device"));
        }
        bump(&mut tx).await?;
        tx.commit().await?;
        Ok(())
    }
}

/// Marks an unexpired, unused code as used; `false` when there is no such code.
async fn take_code(tx: &mut Transaction<'_, Sqlite>, code_hash: &str, now: i64) -> Result<bool> {
    let used = sqlx::query(
        "UPDATE enrollments SET used_at = ? \
         WHERE code_hash = ? AND used_at IS NULL AND expires_at > ?",
    )
    .bind(now)
    .bind(code_hash)
    .bind(now)
    .execute(&mut **tx)
    .await?;
    Ok(used.rows_affected() > 0)
}

/// Two devices with one Syncthing ID (a Syncthing home copied to another machine) would be
/// one peer for the hub; the second is turned away with a reason the agent logs.
async fn refuse_taken_syncthing_id(
    tx: &mut Transaction<'_, Sqlite>,
    syncthing_id: &str,
    except: Option<&str>,
) -> Result<()> {
    let owner: Option<(String,)> =
        sqlx::query_as("SELECT name FROM devices WHERE syncthing_id = ? AND id IS NOT ?")
            .bind(syncthing_id)
            .bind(except)
            .fetch_optional(&mut **tx)
            .await?;
    match owner {
        Some((name,)) => Err(StoreError::Invalid(format!(
            "this Syncthing device ID is already used by the device \"{name}\"; \
             give this device its own Syncthing (a fresh agent data directory)"
        ))),
        None => Ok(()),
    }
}

/// A new, approved device; refuses a key that is already known.
async fn insert_device(
    tx: &mut Transaction<'_, Sqlite>,
    device: &NewDevice,
    managed: bool,
    now: i64,
) -> Result<String> {
    let known: Option<(String,)> = sqlx::query_as("SELECT id FROM devices WHERE public_key = ?")
        .bind(&device.public_key)
        .fetch_optional(&mut **tx)
        .await?;
    if known.is_some() {
        return Err(StoreError::Invalid("this key is already enrolled".into()));
    }
    refuse_taken_syncthing_id(tx, &device.syncthing_id, None).await?;
    let id = new_id();
    sqlx::query(
        "INSERT INTO devices (id, name, kind, os, public_key, syncthing_id, agent_version, \
         syncthing_version, approved, created_at, last_seen, managed) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?, ?, ?)",
    )
    .bind(&id)
    .bind(&device.name)
    .bind(device.kind.as_str())
    .bind(&device.os)
    .bind(&device.public_key)
    .bind(&device.syncthing_id)
    .bind(&device.agent_version)
    .bind(&device.syncthing_version)
    .bind(now)
    .bind(now)
    .bind(managed)
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
