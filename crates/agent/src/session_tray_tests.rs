//! What the session tells the tray icon.

use super::*;

#[tokio::test]
async fn the_session_tells_the_tray_the_link_the_labels_and_the_apply_errors() {
    let dir = tempfile::tempdir().unwrap();
    let url = zentrale(|mut socket| async move {
        let state = ServerMessage::DesiredState(DesiredState {
            folders: vec![stellwerk_protocol::Folder {
                id: "st-fotos".into(),
                label: "Fotos".into(),
                path: "/home/t/Fotos".into(),
                mode: stellwerk_protocol::FolderMode::SendReceive,
                shared_with: vec![],
                versioning: stellwerk_protocol::Versioning::None,
                ignore_patterns: vec![],
            }],
            ..DesiredState::default()
        });
        socket
            .send(Message::text(serde_json::to_string(&state).unwrap()))
            .await
            .unwrap();
        while let Some(Ok(_)) = socket.next().await {}
    })
    .await;
    let feed = std::sync::Arc::new(Feed::default());
    let mut shown = feed.subscribe();
    let data = dir.path().to_path_buf();
    let writer = feed.clone();
    // Kein Syncthing auf Port 9: das Anwenden schlägt fehl.
    let syncthing = Client::new("http://127.0.0.1:9".parse().unwrap(), "unused");
    let patient = Heartbeat {
        silence: Duration::from_secs(60),
        ..QUICK
    };
    let running =
        tokio::spawn(async move { session_feeding(&data, url, patient, syncthing, &writer).await });
    let applied = tokio::time::timeout(
        Duration::from_secs(20),
        shown.wait_for(|status| !status.errors.is_empty()),
    )
    .await
    .expect("the apply errors reach the tray")
    .unwrap()
    .clone();
    running.abort();
    assert_eq!(applied.link, Link::Connected);
    assert_eq!(applied.label("st-fotos"), "Fotos");
}

/// Ein Gerät ohne Code, das auf die Freigabe wartet, zeigt im Tray den Fingerabdruck.
#[tokio::test]
async fn the_tray_learns_the_fingerprint_while_the_device_waits() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let say = |message: &ServerMessage| Message::text(serde_json::to_string(message).unwrap());
        let challenge = ServerMessage::Challenge { nonce: "n".into() };
        socket.send(say(&challenge)).await.unwrap();
        socket.next().await.unwrap().unwrap(); // the hello
        let waiting = ServerMessage::Waiting {
            fingerprint: "AB12-CD34".into(),
        };
        socket.send(say(&waiting)).await.unwrap();
        while let Some(Ok(_)) = socket.next().await {}
    });
    let dir = tempfile::tempdir().unwrap();
    let feed = std::sync::Arc::new(Feed::default());
    let mut shown = feed.subscribe();
    let writer = feed.clone();
    let data = dir.path().to_path_buf();
    let syncthing = Client::new("http://127.0.0.1:9".parse().unwrap(), "unused");
    let running =
        tokio::spawn(async move { session_feeding(&data, url, QUICK, syncthing, &writer).await });
    let waiting = Link::Waiting {
        fingerprint: "AB12-CD34".into(),
    };
    let seen = tokio::time::timeout(
        Duration::from_secs(5),
        shown.wait_for(|status| status.link == waiting),
    )
    .await;
    running.abort();
    assert!(seen.is_ok(), "the tray never saw the fingerprint");
}
