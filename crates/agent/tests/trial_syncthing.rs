//! Die Probezeit in einem Agenten mit dem festgelegten Syncthing: Nach dem Einlass ist sie vorbei.
//!
//! Downloads the pinned Syncthing on first run into `.syncthing-cache/`.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use stellwerk_agent::run::run_on_trial;
use stellwerk_agent::trial::{self, Me, Times};
use stellwerk_agent::{Network, Options};
use stellwerk_engine::download::ensure_syncthing;
use stellwerk_protocol::messages::ServerMessage;
use tokio_tungstenite::tungstenite::Message;

fn cache_dir() -> PathBuf {
    std::env::var_os("STELLWERK_SYNCTHING_CACHE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.syncthing-cache"))
}

/// Eine Zentrale, die jeden Agenten einlässt.
async fn zentrale() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let mut socket = tokio_tungstenite::accept_async(tcp).await.unwrap();
            let say =
                |message: &ServerMessage| Message::text(serde_json::to_string(message).unwrap());
            let challenge = ServerMessage::Challenge { nonce: "n".into() };
            socket.send(say(&challenge)).await.unwrap();
            socket.next().await.unwrap().unwrap(); // the hello
            let welcome = ServerMessage::Welcome { device: "d".into() };
            socket.send(say(&welcome)).await.unwrap();
            while let Some(Ok(_)) = socket.next().await {}
        }
    });
    url
}

#[tokio::test(flavor = "multi_thread")]
async fn a_welcomed_agent_has_passed_its_trial() {
    let binary = ensure_syncthing(&cache_dir()).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let data_dir = dir.path().join("data");
    stellwerk_agent::join(&data_dir, &zentrale().await, None, None).unwrap();
    let me = |version: &str| Me {
        exe: dir.path().join("stellwerk-agent"),
        version: version.into(),
        syncthing: "v2.2.0".into(),
    };
    trial::expect(&data_dir, &me("0.5.0"), "0.6.0").unwrap();
    let times = Times {
        standing: Duration::from_secs(600),
        after_welcome: Duration::from_millis(200),
    };
    let trial = trial::begin(&data_dir, me("0.6.0"), times).unwrap();
    assert!(trial.is_some());
    let record = data_dir.join("update.json");
    assert!(record.exists());

    let options = Options {
        data_dir,
        syncthing_binary: Some(binary),
        network: Network::Isolated,
        name: None,
        tray: false,
    };
    let passed = async {
        while record.exists() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    };
    let ended = run_on_trial(options, trial, passed);
    let ended = tokio::time::timeout(Duration::from_secs(60), ended).await;
    assert!(matches!(ended, Ok(Ok(()))), "{ended:?}");
}
