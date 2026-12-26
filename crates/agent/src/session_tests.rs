use futures_util::SinkExt;
use tokio::net::TcpListener;
use tokio_tungstenite::WebSocketStream;

use super::*;
use crate::local_ignores;
use stellwerk_protocol::DesiredState;

const QUICK: Heartbeat = Heartbeat {
    every: Duration::from_millis(100),
    silence: Duration::from_millis(400),
    lists: Duration::from_millis(100),
};

/// A Zentrale on 127.0.0.1 that welcomes the agent, then hands the socket to `then`.
async fn zentrale<F, Fut>(then: F) -> String
where
    F: FnOnce(WebSocketStream<tokio::net::TcpStream>) -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let say = |message: &ServerMessage| Message::text(serde_json::to_string(message).unwrap());
        let challenge = ServerMessage::Challenge { nonce: "n".into() };
        socket.send(say(&challenge)).await.unwrap();
        socket.next().await.unwrap().unwrap(); // the hello
        let welcome = ServerMessage::Welcome { device: "d".into() };
        socket.send(say(&welcome)).await.unwrap();
        then(socket).await;
    });
    url
}

async fn session(server: String) -> anyhow::Result<End> {
    let dir = tempfile::tempdir().unwrap();
    session_in(dir.path(), server, QUICK).await
}

async fn session_in(dir: &Path, server: String, heartbeat: Heartbeat) -> anyhow::Result<End> {
    let syncthing = Client::new("http://127.0.0.1:9".parse().unwrap(), "unused");
    session_with(dir, server, heartbeat, syncthing).await
}

async fn session_with(
    dir: &Path,
    server: String,
    heartbeat: Heartbeat,
    syncthing: Client,
) -> anyhow::Result<End> {
    session_feeding(dir, server, heartbeat, syncthing, &Feed::default()).await
}

/// Eine Sitzung, die den Status für das Tray-Icon in `feed` schreibt.
async fn session_feeding(
    dir: &Path,
    server: String,
    heartbeat: Heartbeat,
    syncthing: Client,
    feed: &Feed,
) -> anyhow::Result<End> {
    let mut config = AgentConfig {
        server,
        secret_key: identity::new_secret(),
        enrollment_code: None,
        ca: None,
    };
    let report = Report {
        name: "laptop".into(),
        os: "linux".into(),
        syncthing_id: "AAAA".into(),
        syncthing_version: "v2".into(),
    };
    let (_snapshots, mut status) = watch::channel(Snapshot::default());
    let agent = Agent {
        data_dir: dir,
        syncthing: &syncthing,
        report: &report,
        feed,
        updates: &Updates::default(),
    };
    run(agent, &mut config, &mut status, heartbeat).await.how
}

#[tokio::test]
async fn a_silent_zentrale_counts_as_lost() {
    // Reads nothing, so it answers no ping.
    let url = zentrale(|socket| async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        drop(socket);
    })
    .await;
    let ended = tokio::time::timeout(Duration::from_secs(5), session(url)).await;
    assert!(ended.expect("the session noticed the silence").is_err());
}

/// Eine Meldung, größer als alle Puffer, an eine Zentrale, die nicht liest: Das Senden hängt, und
/// die Frist für das Schweigen muss trotzdem gelten. Windows nimmt die eine Meldung ganz an, dort
/// endet die Sitzung an der Frist des Lesens.
#[tokio::test]
async fn a_zentrale_that_takes_nothing_counts_as_lost() {
    use stellwerk_protocol::status::FolderStatus;

    let url = zentrale(|socket| async move {
        tokio::time::sleep(Duration::from_secs(60)).await;
        drop(socket);
    })
    .await;
    let dir = tempfile::tempdir().unwrap();
    let syncthing = Client::new("http://127.0.0.1:9".parse().unwrap(), "unused");
    let mut config = AgentConfig {
        server: url,
        secret_key: identity::new_secret(),
        enrollment_code: None,
        ca: None,
    };
    let report = Report {
        name: "laptop".into(),
        os: "linux".into(),
        syncthing_id: "AAAA".into(),
        syncthing_version: "v2".into(),
    };
    let folder: FolderStatus = serde_json::from_value(serde_json::json!({
        "folder": "f".repeat(64 << 20), "state": "idle", "global_files": 0,
        "global_bytes": 0, "need_files": 0, "need_bytes": 0, "errors": 0
    }))
    .unwrap();
    let (_snapshots, mut status) = watch::channel(Snapshot {
        folders: vec![folder],
        ..Snapshot::default()
    });
    let agent = Agent {
        data_dir: dir.path(),
        syncthing: &syncthing,
        report: &report,
        feed: &Feed::default(),
        updates: &Updates::default(),
    };
    let session = run(agent, &mut config, &mut status, QUICK);
    let ended = tokio::time::timeout(Duration::from_secs(20), session).await;
    let how = ended
        .expect("the session noticed that nothing goes out")
        .how;
    assert!(how.is_err());
}

/// Takes the connection and never answers the WebSocket handshake, like a proxy whose Zentrale
/// hangs.
#[tokio::test]
async fn a_zentrale_that_never_answers_the_handshake_counts_as_lost() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let _silent = tokio::spawn(async move {
        let _open = listener.accept().await.unwrap();
        std::future::pending::<()>().await;
    });
    let ended = tokio::time::timeout(Duration::from_secs(5), session(url)).await;
    assert!(ended.expect("the session noticed the silence").is_err());
}

#[tokio::test]
async fn pings_keep_a_quiet_connection_open() {
    let (pings_tx, pings_rx) = tokio::sync::oneshot::channel();
    // Reads, and so answers every ping with a pong, but never says anything itself.
    let url = zentrale(|mut socket| async move {
        let mut pings = 0;
        let until = Instant::now() + QUICK.silence * 3;
        while let Ok(Some(Ok(frame))) = tokio::time::timeout_at(until, socket.next()).await {
            pings += usize::from(matches!(frame, Message::Ping(_)));
        }
        let _ = pings_tx.send(pings);
        tokio::time::sleep(Duration::from_secs(10)).await;
    })
    .await;
    let running = tokio::spawn(session(url));
    let pings = tokio::time::timeout(Duration::from_secs(5), pings_rx)
        .await
        .unwrap()
        .unwrap();
    assert!(pings >= 5, "{pings} pings");
    assert!(!running.is_finished(), "{:?}", running.await);
    running.abort();
}

#[tokio::test]
async fn a_browse_request_gets_the_listing_under_its_id() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Fotos")).unwrap();
    let path = dir.path().to_string_lossy().into_owned();
    let (answer_tx, answer_rx) = tokio::sync::oneshot::channel();
    let url = zentrale(move |mut socket| async move {
        let browse = ServerMessage::Browse { id: 42, path };
        let text = serde_json::to_string(&browse).unwrap();
        socket.send(Message::text(text)).await.unwrap();
        while let Some(Ok(frame)) = socket.next().await {
            let Message::Text(text) = frame else { continue };
            if let Ok(listing @ AgentMessage::Listing { .. }) = serde_json::from_str(&text) {
                let _ = answer_tx.send(listing);
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    })
    .await;
    let running = tokio::spawn(session(url));
    let answer = tokio::time::timeout(Duration::from_secs(5), answer_rx)
        .await
        .unwrap()
        .unwrap();
    running.abort();
    let AgentMessage::Listing { id, result } = answer else {
        unreachable!()
    };
    assert_eq!(id, 42);
    let names: Vec<String> = result.unwrap().dirs.into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Fotos"]);
}

/// A changed exclusion list is applied at once, without a new desired state.
#[tokio::test]
async fn a_changed_exclusion_list_is_applied_again() {
    let dir = tempfile::tempdir().unwrap();
    let (applied_tx, mut applied_rx) = tokio::sync::mpsc::unbounded_channel();
    let url = zentrale(move |mut socket| async move {
        let state = ServerMessage::DesiredState(DesiredState {
            revision: 7,
            ..DesiredState::default()
        });
        socket
            .send(Message::text(serde_json::to_string(&state).unwrap()))
            .await
            .unwrap();
        while let Some(Ok(frame)) = socket.next().await {
            let Message::Text(text) = frame else { continue };
            if let Ok(AgentMessage::Applied(applied)) = serde_json::from_str(&text) {
                let _ = applied_tx.send(applied.revision);
            }
        }
    })
    .await;
    let data = dir.path().to_path_buf();
    // Applying against the absent Syncthing takes about 2 s on Windows, where a refused
    // connection is retried; a short silence would end the session meanwhile.
    let patient = Heartbeat {
        silence: Duration::from_secs(60),
        ..QUICK
    };
    let running = tokio::spawn(async move { session_in(&data, url, patient).await });
    let wait = Duration::from_secs(20);
    let first = tokio::time::timeout(wait, applied_rx.recv()).await.unwrap();
    assert_eq!(first, Some(7));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        applied_rx.try_recv().is_err(),
        "unchanged lists apply nothing"
    );

    let lists = local_ignores::dir(dir.path());
    std::fs::create_dir_all(&lists).unwrap();
    std::fs::write(lists.join("spielstand.list"), "/home/t/Games/x.sav\n").unwrap();
    let again = tokio::time::timeout(wait, applied_rx.recv()).await.unwrap();
    assert_eq!(again, Some(7), "the same state, applied with the new list");
    running.abort();
}

/// Das Tray-Icon erfährt aus der Sitzung, dass der Agent verbunden ist, wie seine Ordner
/// heißen und was beim Anwenden fehlschlug.
/// The Zentrale does not send a state again for a failed one, so nothing else would bring
/// the list to Syncthing.
#[tokio::test]
async fn a_list_that_could_not_be_applied_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    // A Syncthing that drops every connection, and counts them.
    let broken = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = broken.local_addr().unwrap();
    let attempts = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = attempts.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = broken.accept().await {
            counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            drop(tcp);
        }
    });
    let (applied_tx, mut applied_rx) = tokio::sync::mpsc::unbounded_channel();
    let url = zentrale(move |mut socket| async move {
        let state = ServerMessage::DesiredState(DesiredState::default());
        socket
            .send(Message::text(serde_json::to_string(&state).unwrap()))
            .await
            .unwrap();
        while let Some(Ok(frame)) = socket.next().await {
            let Message::Text(text) = frame else { continue };
            if let Ok(AgentMessage::Applied(applied)) = serde_json::from_str(&text) {
                let _ = applied_tx.send(applied.errors.len());
            }
        }
    })
    .await;
    let data = dir.path().to_path_buf();
    let patient = Heartbeat {
        silence: Duration::from_secs(60),
        ..QUICK
    };
    let syncthing = Client::new(format!("http://{address}").parse().unwrap(), "unused");
    let running = tokio::spawn(async move { session_with(&data, url, patient, syncthing).await });
    let wait = Duration::from_secs(20);
    tokio::time::timeout(wait, applied_rx.recv()).await.unwrap();

    let lists = local_ignores::dir(dir.path());
    std::fs::create_dir_all(&lists).unwrap();
    std::fs::write(lists.join("spielstand.list"), "/home/t/Games/x.sav\n").unwrap();
    let failed = tokio::time::timeout(wait, applied_rx.recv()).await.unwrap();
    assert_eq!(failed, Some(1), "the broken Syncthing fails the apply");
    let before = attempts.load(std::sync::atomic::Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let after = attempts.load(std::sync::atomic::Ordering::SeqCst);
    running.abort();
    assert!(after > before, "no new attempt after {before} connections");
}

#[tokio::test]
async fn a_running_search_does_not_hold_up_a_browse_request() {
    // Enough directories that walking them all takes far longer than listing one.
    let dir = tempfile::tempdir().unwrap();
    for a in 0..30 {
        for b in 0..30 {
            for c in 0..30 {
                std::fs::create_dir_all(dir.path().join(format!("{a}/{b}/{c}"))).unwrap();
            }
        }
    }
    let path = dir.path().to_string_lossy().into_owned();
    let (first_tx, first_rx) = tokio::sync::oneshot::channel();
    let url = zentrale(move |mut socket| async move {
        let search = ServerMessage::Search {
            id: 1,
            path: path.clone(),
            query: "nowhere to be found".into(),
        };
        let browse = ServerMessage::Browse { id: 2, path };
        for message in [search, browse] {
            let text = serde_json::to_string(&message).unwrap();
            socket.send(Message::text(text)).await.unwrap();
        }
        while let Some(Ok(frame)) = socket.next().await {
            let Message::Text(text) = frame else { continue };
            if let Ok(AgentMessage::Listing { id, .. } | AgentMessage::Matches { id, .. }) =
                serde_json::from_str(&text)
            {
                let _ = first_tx.send(id);
                break;
            }
        }
        tokio::time::sleep(Duration::from_secs(10)).await;
    })
    .await;
    let running = tokio::spawn(session(url));
    let first = tokio::time::timeout(Duration::from_secs(20), first_rx)
        .await
        .unwrap()
        .unwrap();
    running.abort();
    assert_eq!(first, 2, "the listing should not wait for the search");
}

#[test]
fn the_link_after_a_session_says_why_it_ended() {
    let rejected = End::Rejected("unknown device".into());
    assert_eq!(
        link_after(Some(&rejected)),
        Link::Rejected {
            reason: "unknown device".into()
        }
    );
    assert_eq!(link_after(Some(&End::Closed)), Link::Offline);
    assert_eq!(link_after(None), Link::Offline);
}

#[path = "session_retry_tests.rs"]
mod retry;

#[path = "session_tray_tests.rs"]
mod tray;

#[path = "session_folder_tests.rs"]
mod folder;
