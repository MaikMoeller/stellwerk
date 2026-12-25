//! Ein Update, dessen Migration ansteht, während für die Kopie der Datenbank kein Platz ist.
#![cfg(unix)]

use std::path::Path;
use std::process::{Command, Output, Stdio};

use sqlx::SqlitePool;
use sqlx::sqlite::SqliteConnectOptions;

async fn open(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    SqlitePool::connect_with(options).await.unwrap()
}

/// Öffnet die Datenbank mit dem echten Programm. `limit` begrenzt die Größe jeder Datei, die es
/// schreibt (in Blöcken der Shell, höchstens 1 MB); so scheitert die Kopie wie auf einem vollen
/// Laufwerk, ohne dass der Test eines braucht.
fn set_password(data: &Path, limit: &str) -> Output {
    let script = format!(
        "trap '' XFSZ; ulimit -f {limit}; echo geheimgeheim | \"$0\" --data-dir \"$1\" set-password"
    );
    Command::new("sh")
        .args(["-c", &script, env!("CARGO_BIN_EXE_stellwerk")])
        .arg(data)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[tokio::test]
async fn an_update_without_room_for_the_copy_stops_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("stellwerk.db");
    let pool = open(&database).await;
    sqlx::migrate!("./migrations")
        .run_to(5, &pool)
        .await
        .unwrap();
    for sql in [
        "CREATE TABLE filler (x)",
        "INSERT INTO filler VALUES (zeroblob(3000000))",
    ] {
        sqlx::query(sql).execute(&pool).await.unwrap();
    }
    pool.close().await;

    let refused = set_password(dir.path(), "1000");
    assert!(!refused.status.success());
    let text = String::from_utf8_lossy(&refused.stderr);
    for part in [
        "stellwerk.db.schema-5",
        "needs up to 4 MB",
        "unchanged",
        "#no-copy-before-update",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let names: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["stellwerk.db"], "nothing half is left");

    let pool = open(&database).await;
    let (schema,): (i64,) = sqlx::query_as("SELECT max(version) FROM _sqlx_migrations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(schema, 5);
    pool.close().await;

    let updated = set_password(dir.path(), "unlimited");
    assert!(updated.status.success(), "{updated:?}");
    assert!(dir.path().join("stellwerk.db.schema-5").exists());
}
