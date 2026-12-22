//! Ein Soll-Zustand, dessen Anwenden scheitert oder lange dauert.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use super::*;

const WAIT: Duration = Duration::from_secs(20);
const PATIENT: Heartbeat = Heartbeat {
    silence: Duration::from_secs(60),
    ..QUICK
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mood {
    /// Antwortet mit 500 und diesem Text.
    Broken(&'static str),
    /// Nimmt die Anfrage an und antwortet erst nach dem nächsten Wechsel.
    Hanging,
    Well,
}

/// Ein Syncthing ohne Ordner und Geräte, dessen Zustand der Test wechselt.
struct Syncthing {
    client: Client,
    mood: watch::Sender<Mood>,
    requests: Arc<AtomicUsize>,
}

impl Syncthing {
    async fn start(mood: Mood) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (mood, moods) = watch::channel(mood);
        let requests = Arc::new(AtomicUsize::new(0));
        let counted = requests.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(answer(tcp, moods.clone(), counted.clone()));
            }
        });
        Self {
            client: Client::new(format!("http://{address}").parse().unwrap(), "unused"),
            mood,
            requests,
        }
    }

    /// Wartet, bis noch `count` Anfragen gekommen sind.
    async fn requests(&self, count: usize) {
        let until = self.requests.load(Ordering::SeqCst) + count;
        tokio::time::timeout(WAIT, async {
            while self.requests.load(Ordering::SeqCst) < until {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("no further attempt");
    }
}

async fn answer(
    mut tcp: tokio::net::TcpStream,
    mut moods: watch::Receiver<Mood>,
    requests: Arc<AtomicUsize>,
) {
    let _ = tcp.read(&mut [0; 4096]).await;
    requests.fetch_add(1, Ordering::SeqCst);
    let Ok(mood) = moods
        .wait_for(|mood| *mood != Mood::Hanging)
        .await
        .map(|m| *m)
    else {
        return;
    };
    let (status, body) = match mood {
        Mood::Broken(reason) => ("500 Internal Server Error", reason),
        // Both requests of a reconcile read what they need from this.
        _ => ("200 OK", r#"{"myID":"AAAA","devices":[],"folders":[]}"#),
    };
    let length = body.len();
    let reply =
        format!("HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}");
    let _ = tcp.write_all(reply.as_bytes()).await;
}

/// Eine Zentrale, die schickt, was der Test ihr gibt, und meldet, was der Agent sagt.
async fn relay() -> (
    String,
    UnboundedSender<ServerMessage>,
    UnboundedReceiver<AgentMessage>,
) {
    let (say, mut to_agent) = unbounded_channel::<ServerMessage>();
    let (heard, from_agent) = unbounded_channel();
    let url = zentrale(move |mut socket| async move {
        loop {
            tokio::select! {
                Some(message) = to_agent.recv() => {
                    let text = serde_json::to_string(&message).unwrap();
                    socket.send(Message::text(text)).await.unwrap();
                }
                frame = socket.next() => {
                    let Some(Ok(frame)) = frame else { return };
                    let Message::Text(text) = frame else { continue };
                    let message: AgentMessage = serde_json::from_str(&text).unwrap();
                    if !matches!(message, AgentMessage::Status(_)) {
                        let _ = heard.send(message);
                    }
                }
            }
        }
    })
    .await;
    (url, say, from_agent)
}

fn state(revision: u64) -> ServerMessage {
    ServerMessage::DesiredState(DesiredState {
        revision,
        ..DesiredState::default()
    })
}

/// Die nächste Nachricht, die ein `Applied` sein muss: Revision und Fehler.
async fn applied(heard: &mut UnboundedReceiver<AgentMessage>) -> (u64, Vec<String>) {
    let message = tokio::time::timeout(WAIT, heard.recv())
        .await
        .expect("an answer");
    let Some(AgentMessage::Applied(applied)) = message else {
        panic!("{message:?}");
    };
    let errors = applied.errors.into_iter().map(|e| e.message).collect();
    (applied.revision, errors)
}

fn run_session(url: String, syncthing: &Syncthing) -> tokio::task::JoinHandle<()> {
    let client = syncthing.client.clone();
    tokio::spawn(async move {
        let dir = tempfile::tempdir().unwrap();
        let ended = session_with(dir.path(), url, PATIENT, client).await;
        panic!("the session ended: {ended:?}");
    })
}

/// Die Zentrale schickt denselben Zustand nicht noch einmal, also wiederholt der Agent ihn;
/// gemeldet wird nur, was sich ändert.
#[tokio::test]
async fn a_failed_state_is_tried_again_and_reported_when_its_errors_change() {
    let syncthing = Syncthing::start(Mood::Broken("disk full")).await;
    let (url, say, mut heard) = relay().await;
    let running = run_session(url, &syncthing);
    say.send(state(7)).unwrap();
    let (revision, errors) = applied(&mut heard).await;
    assert_eq!((revision, errors.len()), (7, 1), "{errors:?}");
    assert!(errors[0].contains("disk full"), "{errors:?}");

    syncthing.requests(3).await;
    assert!(heard.is_empty(), "the same error reported again");

    syncthing.mood.send_replace(Mood::Broken("read-only"));
    let (_, errors) = applied(&mut heard).await;
    assert!(errors[0].contains("read-only"), "{errors:?}");

    syncthing.mood.send_replace(Mood::Well);
    assert_eq!(applied(&mut heard).await, (7, vec![]));
    running.abort();
}

/// Ein Syncthing, das hängt, darf die Verbindung nicht mit aufhalten: Die Zentrale hielte das
/// Gerät sonst nach 90 s für weg. Von den Zuständen, die inzwischen kommen, zählt der neueste.
#[tokio::test]
async fn a_long_apply_holds_up_nothing_and_the_newest_state_follows() {
    let syncthing = Syncthing::start(Mood::Hanging).await;
    let (url, say, mut heard) = relay().await;
    let running = run_session(url, &syncthing);
    say.send(state(1)).unwrap();
    syncthing.requests(1).await;
    say.send(state(2)).unwrap();
    say.send(state(3)).unwrap();
    let path = std::env::temp_dir().to_string_lossy().into_owned();
    say.send(ServerMessage::Browse { id: 9, path }).unwrap();
    let answer = tokio::time::timeout(WAIT, heard.recv()).await;
    assert!(
        matches!(answer, Ok(Some(AgentMessage::Listing { id: 9, .. }))),
        "{answer:?}"
    );

    syncthing.mood.send_replace(Mood::Well);
    assert_eq!(applied(&mut heard).await, (1, vec![]));
    assert_eq!(applied(&mut heard).await, (3, vec![]));
    running.abort();
}

/// Die nächste Sitzung fragt Syncthing sonst nach dem Ist-Zustand, während noch Änderungen dieser
/// Sitzung unterwegs sind.
#[tokio::test]
async fn a_session_ends_after_the_apply_it_began() {
    let syncthing = Syncthing::start(Mood::Hanging).await;
    let (close, closed) = tokio::sync::oneshot::channel::<()>();
    let url = zentrale(move |mut socket| async move {
        let text = serde_json::to_string(&state(1)).unwrap();
        socket.send(Message::text(text)).await.unwrap();
        let _ = closed.await;
        socket.close(None).await.unwrap();
        // Until the agent is gone: dropping the socket with a ping unread would reset it.
        while let Some(Ok(_)) = socket.next().await {}
    })
    .await;
    let client = syncthing.client.clone();
    let session = tokio::spawn(async move {
        let dir = tempfile::tempdir().unwrap();
        session_with(dir.path(), url, PATIENT, client).await
    });
    syncthing.requests(1).await;
    close.send(()).unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!session.is_finished(), "left its apply behind");

    syncthing.mood.send_replace(Mood::Well);
    let ended = tokio::time::timeout(WAIT, session).await.unwrap().unwrap();
    assert_eq!(ended.unwrap(), End::Closed);
    // The configuration and the own ID: the whole reconcile ran.
    assert_eq!(syncthing.requests.load(Ordering::SeqCst), 2);
}

/// Tray und Statusdatei zeigen die Trennung gleich, nicht erst, wenn Syncthing fertig ist.
#[tokio::test]
async fn a_lost_connection_shows_at_once_during_an_apply() {
    let syncthing = Syncthing::start(Mood::Hanging).await;
    let (close, closed) = tokio::sync::oneshot::channel::<()>();
    let url = zentrale(move |mut socket| async move {
        let text = serde_json::to_string(&state(1)).unwrap();
        socket.send(Message::text(text)).await.unwrap();
        let _ = closed.await;
    })
    .await;
    let feed = Arc::new(Feed::default());
    let mut shown = feed.subscribe();
    let client = syncthing.client.clone();
    let session = tokio::spawn(async move {
        let dir = tempfile::tempdir().unwrap();
        session_feeding(dir.path(), url, PATIENT, client, &feed).await
    });
    syncthing.requests(1).await;
    assert_eq!(shown.borrow_and_update().link, Link::Connected);
    close.send(()).unwrap();
    let offline = shown.wait_for(|status| status.link == Link::Offline);
    let seen = tokio::time::timeout(Duration::from_secs(10), offline).await;
    assert!(matches!(seen, Ok(Ok(_))), "still shown as connected");
    assert!(!session.is_finished(), "the apply is still running");
    session.abort();
}
