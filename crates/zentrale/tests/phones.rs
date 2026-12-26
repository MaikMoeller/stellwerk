//! Ein Android-Handy ohne Agent, gespielt von einem isolierten Syncthing: Es bekommt die
//! Geräte-ID und Adresse des Hubs (wie nach dem QR-Scan in Syncthing-Fork), klopft am Hub an,
//! wird in der Zentrale angenommen, bekommt den Ordner als Einladung, nimmt sie per REST an und
//! sendet; das Foto kommt über den Hub auf einem Laptop mit Agent an. Fortschritt, Gründe und
//! Online kommen aus Sicht des Hubs; Entfernen nimmt es auch dem Hub.

mod common;

use std::path::{Path, PathBuf};

use axum::Router;
use axum::http::StatusCode;
use common::browser::{Browser, logged_in};
use common::{pair_agent, start_zentrale, syncthing_binary, wait_for, wait_for_file};
use serde_json::json;
use stellwerk_engine::process::{Instance, SpawnOptions, start as start_syncthing};
use stellwerk_protocol::{DesiredState, DeviceId, Folder, FolderMode, Peer, Versioning};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::model::{self, Hub};
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{ShareChange, now};

/// Zentrale, Admin im Browser und das Handy.
struct World {
    app: App,
    hub: Hub,
    router: Router,
    admin: Browser,
    phone: Instance,
    phone_id: String,
    /// Ein Laptop mit Agent, der die Fotos empfängt.
    laptop: String,
    dir: PathBuf,
}

impl World {
    /// Was man in Syncthing-Fork einstellt: der Hub als Gerät mit Adresse, dazu die Ordner,
    /// deren Einladung man angenommen hat.
    async fn configure_phone(&self, folders: Vec<Folder>) {
        let state = DesiredState {
            revision: 1,
            peers: vec![Peer {
                device_id: DeviceId::new(&self.hub.syncthing_id),
                name: "Stellwerk".into(),
                addresses: vec![self.hub.address.clone()],
            }],
            folders,
        };
        stellwerk_engine::reconcile(self.phone.client(), &state)
            .await
            .unwrap();
    }

    /// `share` des Handys im Ordner, aus Sicht des Hubs.
    async fn share(&self, folder: &str, device: &str) -> Option<String> {
        let (_, status) = self.admin.get(&self.router, "/api/status").await;
        let share = &status["hub"]["completion"][folder][device]["share"];
        Some(share.as_str()?.to_string())
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_without_an_agent_is_approved_invited_and_seen_through_the_hub() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let router = router(app.clone());
    let admin = logged_in(&router, &app).await;
    let agent = pair_agent(&zentrale, tmp.path().join("laptop")).await;
    let laptop = wait_for("the laptop to pair", || async {
        let device = app
            .store()
            .config()
            .await
            .ok()?
            .devices
            .into_iter()
            .next()?;
        app.online_devices()
            .contains_key(&device.id)
            .then_some(device.id)
    })
    .await;
    let home = tmp.path().join("phone-home");
    let phone = start_syncthing(&SpawnOptions::isolated(syncthing_binary().await, home).unwrap())
        .await
        .unwrap();
    let world = World {
        hub: app.hub().clone(),
        phone_id: phone.client().my_id().await.unwrap(),
        app,
        router,
        admin,
        phone,
        laptop,
        dir: tmp.path().to_path_buf(),
    };

    let device_id = knocks_and_is_approved(&world).await;
    let folder = accepts_the_invitation(&world, &device_id).await;
    is_explained_from_the_hub(&world, &folder, &device_id).await;
    is_removed_from_the_hub(&world, &device_id).await;

    world.phone.stop().await.unwrap();
    agent.stop().await;
    zentrale.stop().await.unwrap();
}

async fn knocks_and_is_approved(world: &World) -> String {
    world.configure_phone(vec![]).await;
    let pending = wait_for("the phone to knock at the hub", || async {
        let (_, status) = world.admin.get(&world.router, "/api/status").await;
        Some(status["pending"].as_array()?.first()?.clone())
    })
    .await;
    assert_eq!(pending["syncthingId"], world.phone_id.as_str());

    // Kleinbuchstaben und ohne Striche, wie abgetippt: der Hub prüft und nennt die echte Form.
    let typed = world.phone_id.replace('-', "").to_lowercase();
    let body = Some(json!({ "syncthingId": typed }));
    let mut admin = world.admin.clone();
    let (status, device) = admin
        .send(&world.router, "POST", "/api/phones", body.clone())
        .await;
    assert_eq!(status, StatusCode::CREATED, "{device}");
    assert_eq!(device["managed"], false);
    assert_eq!(device["kind"], "phone");
    assert_eq!(device["syncthingId"], world.phone_id.as_str());
    let (status, _) = admin.send(&world.router, "POST", "/api/phones", body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "a phone is added once");
    let device_id = device["id"].as_str().unwrap().to_string();

    wait_for("the phone to be online through the hub", || async {
        let (_, overview) = world.admin.get(&world.router, "/api/overview").await;
        let devices = overview["devices"].as_array()?;
        let phone = devices.iter().find(|d| d["id"] == device_id.as_str())?;
        (phone["online"] == true).then_some(())
    })
    .await;
    let (_, status) = world.admin.get(&world.router, "/api/status").await;
    assert_eq!(
        status["pending"],
        json!([]),
        "an approved phone waits no longer"
    );
    device_id
}

/// „Kamera sichern“: ein neuer Ordner, den das Handy sendet und der Laptop empfängt. Die
/// Einladung ist offen, bis das Handy sie annimmt; danach kommt das Foto am Hub und auf dem
/// Laptop an.
async fn accepts_the_invitation(world: &World, device_id: &str) -> model::Folder {
    let store = world.app.store();
    let folder = store.create_folder("Kamera", now()).await.unwrap();
    let on_laptop = world.dir.join("laptop-Kamera");
    let changes = [
        ShareChange {
            folder_id: folder.id.clone(),
            device_id: device_id.to_string(),
            mode: Some(FolderMode::SendOnly),
            path: None,
        },
        ShareChange {
            folder_id: folder.id.clone(),
            device_id: world.laptop.clone(),
            mode: Some(FolderMode::ReceiveOnly),
            path: Some(on_laptop.to_string_lossy().into_owned()),
        },
    ];
    store.apply_shares(&changes).await.unwrap();
    world.app.changed().await.unwrap();
    wait_for("the invitation to be open", || async {
        (world.share(&folder.id, device_id).await? == "offered").then_some(())
    })
    .await;

    let camera = world.dir.join("phone-DCIM");
    std::fs::create_dir_all(&camera).unwrap();
    std::fs::write(camera.join("IMG_0001.jpg"), "a photo").unwrap();
    let accepted = Folder {
        id: folder.syncthing_folder_id.clone(),
        label: folder.label.clone(),
        path: camera.to_string_lossy().into_owned(),
        mode: FolderMode::SendOnly,
        shared_with: vec![DeviceId::new(&world.hub.syncthing_id)],
        versioning: Versioning::None,
        ignore_patterns: vec![],
    };
    world.configure_phone(vec![accepted]).await;
    let hub_dir = Path::new(&world.hub.folders_dir).join(&folder.syncthing_folder_id);
    wait_for_file(&hub_dir.join("IMG_0001.jpg"), "a photo").await;
    wait_for_file(&on_laptop.join("IMG_0001.jpg"), "a photo").await;
    wait_for("the invitation to be accepted", || async {
        (world.share(&folder.id, device_id).await? == "accepted").then_some(())
    })
    .await;
    folder
}

/// Was der Server hat und das Handy nicht, zählt der Hub als fehlend; die Gründe kommen aus
/// seiner Sicht, und was nur ein Agent kann, gibt es nicht.
async fn is_explained_from_the_hub(world: &World, folder: &model::Folder, device_id: &str) {
    let hub_dir = Path::new(&world.hub.folders_dir).join(&folder.syncthing_folder_id);
    std::fs::write(hub_dir.join("from-the-pc.txt"), "only on the server").unwrap();
    let why = format!("/api/folders/{}/devices/{device_id}/why", folder.id);
    let explained = wait_for("the hub to count the file as missing", || async {
        let (_, json) = world.admin.get(&world.router, &why).await;
        (json["items"].as_array()?.len() == 1).then_some(json)
    })
    .await;
    assert_eq!(explained["source"], "server", "{explained}");
    assert_eq!(explained["items"][0]["path"], "from-the-pc.txt");
    assert_eq!(explained["canRevert"], false);

    let revert = format!("/api/folders/{}/devices/{device_id}/revert", folder.id);
    let browse = format!("/api/devices/{device_id}/browse?path=");
    let mut admin = world.admin.clone();
    for (method, uri) in [("POST", revert), ("GET", browse)] {
        let (status, _) = admin.send(&world.router, method, &uri, None).await;
        assert_eq!(status, StatusCode::CONFLICT, "{uri}");
    }
}

async fn is_removed_from_the_hub(world: &World, device_id: &str) {
    let uri = format!("/api/devices/{device_id}");
    let mut admin = world.admin.clone();
    let (status, _) = admin.send(&world.router, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    wait_for("the hub to forget the phone", || async {
        let config = world.app.hub_client().config().await.ok()?;
        let known = config.devices.iter().any(|d| d.device_id == world.phone_id);
        (!known).then_some(())
    })
    .await;
}

/// Eine abgetippte Geräte-ID mit Tippfehler ist ein Fehler der Eingabe (400), kein Ausfall des
/// Hubs (502) – beim Annehmen wie beim Verwerfen eines Anklopfens. Die eigene ID des Hubs wird
/// nicht als Handy angenommen, auch nicht klein und ohne Striche geschrieben.
#[tokio::test(flavor = "multi_thread")]
async fn a_mistyped_device_id_is_a_bad_request_not_a_dead_hub() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;

    let (status, answer) = admin
        .send(
            &router,
            "DELETE",
            "/api/phones/pending/P56IOI7-MZJNU2Y",
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    let (status, answer) = admin
        .send(
            &router,
            "POST",
            "/api/phones",
            Some(json!({ "syncthingId": "P56IOI7-MZJNU2Y" })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");

    let own = app.hub().syncthing_id.replace('-', "").to_lowercase();
    let (status, answer) = admin
        .send(
            &router,
            "POST",
            "/api/phones",
            Some(json!({ "syncthingId": own })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert!(app.store().config().await.unwrap().devices.is_empty());

    zentrale.stop().await.unwrap();
}

/// Ein Handy, das schon verbunden ist, wenn der Ordner geteilt wird: Es schickt dem Hub keine
/// neue ClusterConfig, solange es die Einladung nicht annimmt (lib/model/model.go, nur
/// `CommitConfiguration` und `promoteConnections` senden eine). Ohne Wechsel der Verbindungen
/// – hier eine einzige Verbindung (`numConnections` 1), sonst im Dauerbetrieb genauso – muss
/// die Einladung trotzdem als offen erscheinen.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_shared_with_a_phone_that_is_connected_already_shows_as_offered() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let home = tmp.path().join("phone-home");
    let options = SpawnOptions::isolated(syncthing_binary().await, home.clone()).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let seed = stellwerk_engine::process::seed_config(&options.listen_address, false).replace(
        "</configuration>",
        "    <defaults><device id=\"\"><numConnections>1</numConnections></device></defaults>\n</configuration>",
    );
    std::fs::write(home.join("config.xml"), seed).unwrap();
    let phone = start_syncthing(&options).await.unwrap();
    let phone_id = phone.client().my_id().await.unwrap();
    let hub = app.hub().clone();
    let state = DesiredState {
        revision: 1,
        peers: vec![Peer {
            device_id: DeviceId::new(&hub.syncthing_id),
            name: "Stellwerk".into(),
            addresses: vec![hub.address.clone()],
        }],
        folders: vec![],
    };
    stellwerk_engine::reconcile(phone.client(), &state)
        .await
        .unwrap();
    let body = Some(json!({ "syncthingId": phone_id }));
    let (status, device) = admin.send(&router, "POST", "/api/phones", body).await;
    assert_eq!(status, StatusCode::CREATED, "{device}");
    let device_id = device["id"].as_str().unwrap().to_string();
    wait_for("the phone to be online through the hub", || async {
        let (_, overview) = admin.get(&router, "/api/overview").await;
        let devices = overview["devices"].as_array()?;
        let phone = devices.iter().find(|d| d["id"] == device_id.as_str())?;
        (phone["online"] == true).then_some(())
    })
    .await;
    // Bis die Verbindung steht und nichts mehr nachkommt.
    tokio::time::sleep(std::time::Duration::from_secs(5)).await;

    let store = app.store();
    let folder = store.create_folder("Kamera", now()).await.unwrap();
    let share = ShareChange {
        folder_id: folder.id.clone(),
        device_id: device_id.clone(),
        mode: Some(FolderMode::SendOnly),
        path: None,
    };
    store.apply_shares(&[share]).await.unwrap();
    app.changed().await.unwrap();
    let mut last = serde_json::Value::Null;
    for _ in 0..60 {
        let (_, status) = admin.get(&router, "/api/status").await;
        last = status["hub"]["completion"][&folder.id][&device_id]["share"].clone();
        if last == "offered" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    }
    assert_eq!(
        last, "offered",
        "the invitation is open while the phone is connected"
    );

    phone.stop().await.unwrap();
    zentrale.stop().await.unwrap();
}

/// Das Syncthing eines entfernten Computers läuft mit seinem Agenten weiter. Es soll nicht als
/// Handy erscheinen: Einmal angenommen, ließe sich der Computer nicht mehr koppeln.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_computer_does_not_knock_like_a_phone_and_can_be_paired_again() {
    let tmp = tempfile::tempdir().unwrap();
    let zentrale = start_zentrale(tmp.path()).await;
    let app = zentrale.app.clone();
    let router = router(app.clone());
    let mut admin = logged_in(&router, &app).await;
    let dir = tmp.path().join("laptop");
    let agent = pair_agent(&zentrale, dir.clone()).await;
    let connected = || async {
        let config = app.store().config().await.ok()?;
        let device = config.devices.into_iter().next()?;
        let mut hub = app.hub_client().connections().await.ok()?.into_iter();
        let online = hub.any(|c| c.device == device.syncthing_id && c.connected);
        online.then_some(device)
    };
    let laptop = wait_for("the laptop at the hub", connected).await;
    let uri = format!("/api/devices/{}", laptop.id);
    let (status, _) = admin.send(&router, "DELETE", &uri, None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    wait_for("the hub to turn the laptop away", || async {
        let config = app.hub_client().config_raw().await.ok()?;
        let ignored = config["remoteIgnoredDevices"].as_array()?;
        let known = |d: &serde_json::Value| d["deviceID"] == laptop.syncthing_id.as_str();
        ignored.iter().any(known).then_some(())
    })
    .await;
    let pending = async || {
        let (_, status) = admin.get(&router, "/api/status").await;
        status["pending"].clone()
    };
    // Hat es vorher noch angeklopft, vergisst Syncthing das wieder.
    wait_for("nobody to knock", || async {
        (pending().await == json!([])).then_some(())
    })
    .await;
    for _ in 0..15 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        assert_eq!(pending().await, json!([]));
    }

    agent.stop().await;
    let agent = pair_agent(&zentrale, dir).await;
    let again = wait_for("the laptop to be back", connected).await;
    assert_eq!(again.syncthing_id, laptop.syncthing_id);
    agent.stop().await;
    zentrale.stop().await.unwrap();
}
