use super::*;
use crate::status::Link;
use stellwerk_engine::Client;

fn offline_config(server: String) -> AgentConfig {
    AgentConfig {
        server,
        secret_key: crate::identity::new_secret(),
        enrollment_code: None,
        ca: None,
    }
}

/// Was eine Sitzung braucht, ohne ein Syncthing dahinter.
struct Offline {
    dir: tempfile::TempDir,
    config: AgentConfig,
    client: Client,
    report: Report,
    feed: Feed,
    updates: Updates,
}

impl Offline {
    fn new(server: String) -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            config: offline_config(server),
            client: Client::new("http://127.0.0.1:9".parse().unwrap(), "unused"),
            report: Report {
                name: "laptop".into(),
                os: "linux".into(),
                syncthing_id: "AAAA".into(),
                syncthing_version: "v2".into(),
            },
            feed: Feed::default(),
            updates: Updates::default(),
        }
    }

    fn session(&self) -> Agent<'_> {
        Agent {
            data_dir: self.dir.path(),
            syncthing: &self.client,
            report: &self.report,
            feed: &self.feed,
            updates: &self.updates,
        }
    }
}

fn waits_after_failures(count: usize) -> Vec<u64> {
    let mut pause = MIN_PAUSE;
    (0..count)
        .map(|_| {
            let (wait, next) = backoff(None, pause);
            pause = next;
            wait.as_secs()
        })
        .collect()
}

#[test]
fn failures_wait_one_second_then_double_up_to_thirty() {
    assert_eq!(waits_after_failures(7), [1, 2, 4, 8, 16, 30, 30]);
}

/// Eine Abweisung erreicht das Tray-Icon, mit ihrem Grund, während der Agent eine Minute
/// wartet.
#[tokio::test]
async fn a_rejection_reaches_the_tray_while_the_agent_waits() {
    use futures_util::SinkExt;
    use stellwerk_protocol::messages::ServerMessage;
    use tokio_tungstenite::tungstenite::Message;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let rejected = ServerMessage::Rejected {
                reason: "this device is blocked".into(),
            };
            let text = serde_json::to_string(&rejected).unwrap();
            socket.send(Message::text(text)).await.unwrap();
        }
    });
    let agent = Offline::new(server);
    let mut config = agent.config.clone();
    let mut shown = agent.feed.subscribe();
    let (_snapshots, mut status) = watch::channel(Snapshot::default());
    let rejected = Link::Rejected {
        reason: "this device is blocked".into(),
    };
    tokio::select! {
        () = follow_zentrale(agent.session(), &mut config, &mut status) => panic!("ended without an update"),
        seen = shown.wait_for(|status| status.link == rejected) => assert!(seen.is_ok()),
        () = tokio::time::sleep(Duration::from_secs(10)) => panic!("the tray never heard of the rejection"),
    }
}

#[test]
fn only_zero_turns_the_tray_off() {
    assert!(tray_wanted(None));
    assert!(tray_wanted(Some("1")));
    assert!(!tray_wanted(Some("0")));
}

#[test]
fn a_rejection_or_a_closed_session_starts_over() {
    let rejected = End::Rejected("no".into());
    assert_eq!(
        backoff(Some(&rejected), MAX_PAUSE),
        (REJECTED_PAUSE, MIN_PAUSE)
    );
    assert_eq!(
        backoff(Some(&End::Closed), MAX_PAUSE),
        (MIN_PAUSE, MIN_PAUSE)
    );
}

/// Ein langer Ausfall lässt die Pause wachsen; eine Sitzung, die danach zustande kam, beginnt
/// wieder unten, auch wenn sie mit einem Fehler endet (Standby, Router neu gestartet). Mit echter
/// Uhr: Eine angehaltene springt zur nächsten Frist, während noch Daten unterwegs sind.
#[tokio::test]
async fn a_session_that_was_welcomed_starts_the_pauses_over() {
    use futures_util::{SinkExt, StreamExt};
    use stellwerk_protocol::messages::ServerMessage;
    use tokio_tungstenite::tungstenite::Message;

    /// Pausen von 1, 2 und 4 s; die nächste wäre 8 s lang.
    const REFUSED: usize = 3;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let zentrale = async move {
        for _ in 0..REFUSED {
            drop(listener.accept().await.unwrap());
        }
        let (tcp, _) = listener.accept().await.unwrap();
        let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
        let say = |message: &ServerMessage| Message::text(serde_json::to_string(message).unwrap());
        let challenge = ServerMessage::Challenge { nonce: "n".into() };
        socket.send(say(&challenge)).await.unwrap();
        socket.next().await.unwrap().unwrap(); // the hello
        let welcome = ServerMessage::Welcome { device: "d".into() };
        socket.send(say(&welcome)).await.unwrap();
        // The first status shows that the welcome arrived; then the line breaks without a close.
        socket.next().await.unwrap().unwrap();
        drop(socket);
        let lost = tokio::time::Instant::now();
        let _again = listener.accept().await.unwrap();
        lost.elapsed()
    };
    let agent = Offline::new(server);
    let mut config = agent.config.clone();
    let (_snapshots, mut status) = watch::channel(Snapshot::default());
    let pause = tokio::select! {
        () = follow_zentrale(agent.session(), &mut config, &mut status) => panic!("ended without an update"),
        pause = zentrale => pause,
    };
    assert!(pause < Duration::from_secs(5), "waited {pause:?}");
}

/// Das Update läuft weiter, wenn seine Sitzung abbricht; danach muss der Agent enden, obwohl
/// niemand mehr die Antwort bekommt.
#[tokio::test]
async fn an_update_that_outlives_its_session_still_ends_the_agent() {
    let agent = Offline::new("http://127.0.0.1:9".into());
    let mut config = agent.config.clone();
    let (_snapshots, mut status) = watch::channel(Snapshot::default());
    let mut shown = agent.feed.subscribe();
    let finish = async {
        // Die erste Sitzung ist gescheitert.
        let offline = shown.wait_for(|status| status.link == Link::Offline);
        assert!(offline.await.is_ok());
        agent.updates.run(async { Ok(()) }).await.unwrap();
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = follow_zentrale(agent.session(), &mut config, &mut status) => {}
        () = finish => unreachable!(),
        () = tokio::time::sleep(Duration::from_secs(20)) => panic!("the old agent keeps running"),
    }
}

/// Dasselbe mit einer Sitzung, die steht und von dem Update nichts weiß.
#[tokio::test]
async fn an_update_from_an_earlier_session_ends_a_running_one() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let agent = Offline::new(format!("http://{}", listener.local_addr().unwrap()));
    let mut config = agent.config.clone();
    let (_snapshots, mut status) = watch::channel(Snapshot::default());
    let silent = async {
        let _open = listener.accept().await.unwrap();
        agent.updates.run(async { Ok(()) }).await.unwrap();
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = follow_zentrale(agent.session(), &mut config, &mut status) => {}
        () = silent => unreachable!(),
        () = tokio::time::sleep(ANSWER_TIME * 4) => panic!("the old agent keeps running"),
    }
}

/// Syncthing kann nach einem Update lange starten; der Agent muss sich dabei stoppen lassen.
#[cfg(unix)]
#[tokio::test]
async fn the_agent_stops_while_syncthing_is_still_starting() {
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().to_path_buf();
    config::save(&data_dir, &offline_config("http://127.0.0.1:9".into())).unwrap();
    // The shell writes it: a file open for writing here could be inherited by a program another
    // test starts, and then not be run ("Text file busy").
    let binary = dir.path().join("fake");
    let script =
        r#"printf '#!/bin/sh\ntouch "$0.started"\nexec sleep 3600\n' > "$0" && chmod +x "$0""#;
    let written = std::process::Command::new("sh")
        .args(["-c", script])
        .arg(&binary)
        .status()
        .unwrap();
    assert!(written.success());
    let started = dir.path().join("fake.started");
    let options = Options {
        data_dir,
        syncthing_binary: Some(binary),
        network: Network::Isolated,
        name: None,
        tray: false,
    };
    let shutdown = async {
        while !started.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    let ended = tokio::time::timeout(Duration::from_secs(20), run(options, shutdown)).await;
    assert!(matches!(ended, Ok(Ok(()))), "{ended:?}");
}
