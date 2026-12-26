use super::*;

#[test]
fn a_long_search_is_followed_by_a_longer_pause() {
    let secs = Duration::from_secs;
    assert_eq!(pause_after(Duration::from_millis(5)), SCAN_INTERVAL);
    assert_eq!(pause_after(secs(6)), secs(120));
    assert_eq!(pause_after(secs(600)), MAX_SCAN_INTERVAL);
}

/// Ein Fehler in einem Ordner hält die Suche in den anderen nicht auf, und was dort offen war,
/// bleibt in der Liste und gilt danach nicht als neu.
#[tokio::test]
async fn a_folder_that_cannot_be_searched_keeps_its_conflicts() {
    const COPY: &str = "plan.sync-conflict-20261221-103000-ABCDEFG.txt";
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("stellwerk.db")).await.unwrap();
    let hub = crate::model::Hub {
        syncthing_id: "HUB".into(),
        address: String::new(),
        folders_dir: dir.path().to_string_lossy().into_owned(),
    };
    let client = stellwerk_engine::Client::new("http://127.0.0.1:9".parse().unwrap(), "none");
    let app = App::new(store, hub, client).await.unwrap();
    let mut folders = Vec::new();
    for name in ["Anfang", "Kaputt", "Zuletzt"] {
        let folder = app.store().create_folder(name, now()).await.unwrap();
        let root = root(&app, &folder);
        std::fs::create_dir_all(root.join(FOLDER_MARKER)).unwrap();
        std::fs::write(root.join(COPY), "copy").unwrap();
        folders.push((folder.id, root));
    }
    scan(&app).await.unwrap();
    let reported = || async { app.store().events(100).await.unwrap().len() };
    assert_eq!(reported().await, 3);

    let second = COPY.replace("plan", "notes");
    for (_, root) in &folders {
        std::fs::write(root.join(&second), "copy").unwrap();
    }
    let broken = folders[1].1.clone();
    let find = move |root: &Path| {
        assert_ne!(root, broken, "eine Datei, an der die Suche scheitert");
        files::scan_conflicts(root, &local_time::offset)
    };
    scan_with(&app, find).await.unwrap();
    let found = |id: &str| app.conflicts().get(id).map_or(0, Vec::len);
    let counts: Vec<usize> = folders.iter().map(|(id, _)| found(id)).collect();
    assert_eq!(counts, [2, 1, 2]);
    assert_eq!(reported().await, 5);

    scan(&app).await.unwrap();
    assert_eq!(reported().await, 6, "only the second one there is new");
}
