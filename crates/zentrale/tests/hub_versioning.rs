//! Wie lange der Hub Versionen hält, je Ordner (#93): Die Einstellung landet in der
//! Konfiguration des Hub-Syncthing, „aus“ schaltet die Versionierung dort ab.

mod common;

use common::{start_zentrale, wait_for};
use stellwerk_protocol::Versioning;
use stellwerk_zentrale::store::{FolderUpdate, now};

#[tokio::test]
async fn the_hub_keeps_versions_as_long_as_the_folder_says() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let folder = app.store().create_folder("Fotos", now()).await.unwrap();
    app.changed().await.unwrap();

    let hub_versioning = |expected: (&'static str, Option<&'static str>)| {
        let app = app.clone();
        let syncthing_id = folder.syncthing_folder_id.clone();
        async move {
            wait_for(&format!("hub versioning {expected:?}"), || async {
                let config = app.hub_client().config().await.ok()?;
                let hub = config.folders.into_iter().find(|f| f.id == syncthing_id)?;
                let seen = (
                    hub.versioning.kind.as_str(),
                    hub.versioning.params.get("maxAge").map(String::as_str),
                );
                (seen == (expected.0, expected.1)).then_some(())
            })
            .await;
        }
    };
    // Neu: ein Jahr.
    hub_versioning(("staggered", Some("31536000"))).await;

    let set = |versioning| FolderUpdate {
        versioning: Some(versioning),
        ..FolderUpdate::default()
    };
    app.store()
        .update_folder(&folder.id, &set(Versioning::Staggered { max_age_days: 30 }))
        .await
        .unwrap();
    app.changed().await.unwrap();
    hub_versioning(("staggered", Some("2592000"))).await;

    app.store()
        .update_folder(&folder.id, &set(Versioning::None))
        .await
        .unwrap();
    app.changed().await.unwrap();
    hub_versioning(("", None)).await;

    zentrale.stop().await.unwrap();
}
