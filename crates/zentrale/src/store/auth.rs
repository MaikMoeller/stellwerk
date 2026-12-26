//! Admin password, login sessions and one-time enrollment codes. Only hashes are stored.

use sqlx::FromRow;

use super::{Result, Store};

/// So lange bleibt ein abgelaufener Kopplungscode mindestens gespeichert.
const KEEP_CODES_SECS: i64 = 24 * 60 * 60;

/// A logged-in browser: the session cookie's hash and the CSRF token the UI echoes back.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Session {
    pub token_hash: String,
    pub csrf_token: String,
    pub expires_at: i64,
}

impl Store {
    pub async fn admin_password_hash(&self) -> Result<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as("SELECT password_hash FROM admin WHERE id = 1")
            .fetch_optional(&self.pool)
            .await?;
        Ok(row.map(|(hash,)| hash))
    }

    /// Sets the password, logs out every session and revokes every API token: whoever knew the
    /// old password may have created one.
    pub async fn set_admin_password_hash(&self, hash: &str) -> Result<()> {
        let mut tx = self.write().await?;
        sqlx::query(
            "INSERT INTO admin (id, password_hash) VALUES (1, ?) \
             ON CONFLICT (id) DO UPDATE SET password_hash = excluded.password_hash",
        )
        .bind(hash)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM sessions")
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM api_tokens")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Legt die Sitzung an, wenn `password_hash`, gegen den die Anmeldung geprüft wurde, noch der
    /// gespeicherte ist; ein neues Passwort beendet auch Anmeldungen, die gerade noch warten.
    pub async fn create_session(&self, session: &Session, password_hash: &str) -> Result<bool> {
        let created = sqlx::query(
            "INSERT INTO sessions (token_hash, csrf_token, expires_at) \
             SELECT ?, ?, ? FROM admin WHERE id = 1 AND password_hash = ?",
        )
        .bind(&session.token_hash)
        .bind(&session.csrf_token)
        .bind(session.expires_at)
        .bind(password_hash)
        .execute(&self.writer)
        .await?;
        Ok(created.rows_affected() == 1)
    }

    /// The session if it exists and has not expired; expired ones are cleared on the way.
    pub async fn session(&self, token_hash: &str, now: i64) -> Result<Option<Session>> {
        sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
            .bind(now)
            .execute(&self.writer)
            .await?;
        Ok(sqlx::query_as(
            "SELECT token_hash, csrf_token, expires_at FROM sessions WHERE token_hash = ?",
        )
        .bind(token_hash)
        .fetch_optional(&self.pool)
        .await?)
    }

    pub async fn delete_session(&self, token_hash: &str) -> Result<()> {
        sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .execute(&self.writer)
            .await?;
        Ok(())
    }

    /// Speichert einen Kopplungscode und vergisst die, die über einen Tag vor ihm ablaufen: Bis dahin
    /// kann der Dialog noch fragen, welches Gerät seinen Code benutzt hat.
    pub async fn create_enrollment(&self, code_hash: &str, expires_at: i64) -> Result<()> {
        sqlx::query("DELETE FROM enrollments WHERE expires_at < ?")
            .bind(expires_at.saturating_sub(KEEP_CODES_SECS))
            .execute(&self.writer)
            .await?;
        sqlx::query("INSERT INTO enrollments (code_hash, expires_at) VALUES (?, ?)")
            .bind(code_hash)
            .bind(expires_at)
            .execute(&self.writer)
            .await?;
        Ok(())
    }

    /// The device that used a code, once it has: lets the UI's pairing dialog move on.
    pub async fn enrolled_device(&self, code_hash: &str) -> Result<Option<String>> {
        let row: Option<(Option<String>,)> =
            sqlx::query_as("SELECT device_id FROM enrollments WHERE code_hash = ?")
                .bind(code_hash)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.and_then(|(device,)| device))
    }
}

#[cfg(test)]
mod tests {
    use crate::store::{Session, test_store};

    #[tokio::test]
    async fn old_pairing_codes_do_not_pile_up() {
        let (store, _dir) = test_store().await;
        for (code, expires_at) in [("old", 100), ("fresh", 50_000), ("new", 100_000)] {
            store.create_enrollment(code, expires_at).await.unwrap();
        }
        let codes: Vec<(String,)> =
            sqlx::query_as("SELECT code_hash FROM enrollments ORDER BY code_hash")
                .fetch_all(&store.pool)
                .await
                .unwrap();
        assert_eq!(codes, [("fresh".to_string(),), ("new".to_string(),)]);
    }

    #[tokio::test]
    async fn sessions_expire_and_a_new_password_ends_them() {
        let (store, _dir) = test_store().await;
        let session = |hash: &str, expires_at| Session {
            token_hash: hash.into(),
            csrf_token: "csrf".into(),
            expires_at,
        };
        store.set_admin_password_hash("first").await.unwrap();
        for session in [session("live", 100), session("old", 10)] {
            assert!(store.create_session(&session, "first").await.unwrap());
        }

        assert_eq!(store.session("old", 50).await.unwrap(), None);
        assert_eq!(
            store.session("live", 50).await.unwrap(),
            Some(session("live", 100))
        );

        store.set_admin_password_hash("hash").await.unwrap();
        assert_eq!(store.session("live", 50).await.unwrap(), None);
        assert_eq!(
            store.admin_password_hash().await.unwrap().as_deref(),
            Some("hash")
        );
        let late = store.create_session(&session("late", 100), "first").await;
        assert!(!late.unwrap());
    }
}
