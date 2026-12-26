//! Was am WebSocket der Agenten von Unbekannten ankommen darf: Angriffe gegen die Grenzen aus
//! `docs/security.md` („Limits on the agents' WebSocket“). Die Zahlen stehen hier noch einmal,
//! damit eine geänderte Grenze auffällt.

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::fake_agent::{FakeAgent, SYNCTHING_ID, add_laptop, laptop_hello, serve};
use common::wait_for;
use futures_util::future::join_all;
use futures_util::{SinkExt, StreamExt};
use stellwerk_protocol::DeviceId;
use stellwerk_protocol::messages::{AgentMessage, Directory, Entry, Hello, ServerMessage};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{Data, OpCode};

const MAX_WITHOUT_HELLO: usize = 128;
const MIB: usize = 1024 * 1024;
const MAX_MESSAGE_MIB: usize = 16;
/// Was unterwegs in den Puffern von TCP steckt, wenn die Zentrale nicht mehr liest.
const IN_FLIGHT_MIB: usize = 10;

/// Beide Enden von über 128 Verbindungen liegen in diesem Prozess, macOS erlaubt aber oft nur 256
/// offene Dateien.
fn allow_many_connections() {
    #[cfg(unix)]
    {
        use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
        let maximum = getrlimit(Resource::Nofile).maximum;
        let current = Some(maximum.map_or(4096, |maximum| maximum.min(4096)));
        setrlimit(Resource::Nofile, Rlimit { current, maximum }).unwrap();
    }
}

/// Ob die Zentrale die Verbindung beendet hat oder das gleich tut.
async fn ended(agent: &mut FakeAgent, within: Duration) -> bool {
    let end = async { while let Some(Ok(_)) = agent.0.next().await {} };
    tokio::time::timeout(within, end).await.is_ok()
}

/// Wer viele Verbindungen öffnet und nichts sagt, belegt höchstens 128 und sperrt damit niemanden
/// aus: Ein gekoppelter Agent kommt herein, und wer schon verbunden ist, bleibt es.
#[tokio::test]
async fn silent_connections_are_capped_and_keep_no_paired_agent_out() {
    allow_many_connections();
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    let device = add_laptop(&app).await;
    let mut connected = FakeAgent::connect(addr).await;

    let mut silent = Vec::new();
    for _ in 0..MAX_WITHOUT_HELLO + 20 {
        silent.push(FakeAgent::open(addr).await.0);
    }
    for (number, agent) in silent.iter_mut().take(20).enumerate() {
        let ended = ended(agent, Duration::from_secs(5)).await;
        assert!(ended, "silent connection {number} is still open");
    }
    for agent in &mut silent[20..] {
        assert!(!ended(agent, Duration::from_millis(20)).await);
    }
    assert!(!ended(&mut connected, Duration::from_millis(20)).await);
    assert!(app.online_devices().contains_key(&device));

    let connecting = FakeAgent::connect(addr);
    let paired = tokio::time::timeout(Duration::from_secs(20), connecting).await;
    paired.expect("the paired agent gets in").close().await;
}

/// Schickt eine Nachricht in Stücken von 1 MiB, die nie endet; wie viele die Zentrale nahm.
async fn send_endless_message(agent: &mut FakeAgent) -> usize {
    let piece = "x".repeat(MIB);
    for sent in 0..3 * MAX_MESSAGE_MIB {
        let kind = if sent == 0 {
            Data::Text
        } else {
            Data::Continue
        };
        let frame = Frame::message(piece.clone(), OpCode::Data(kind), false);
        if agent.0.send(Message::Frame(frame)).await.is_err() {
            return sent;
        }
    }
    3 * MAX_MESSAGE_MIB
}

#[tokio::test]
async fn an_endless_message_ends_the_session() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    add_laptop(&app).await;
    let stranger = FakeAgent::open(addr).await.0;
    let paired = FakeAgent::connect(addr).await;

    for (who, mut agent) in [("stranger", stranger), ("paired", paired)] {
        let sent = send_endless_message(&mut agent).await;
        assert!(
            sent <= MAX_MESSAGE_MIB + IN_FLIGHT_MIB,
            "{who}: the Zentrale took {sent} MiB"
        );
    }
    wait_for("the session to end", || async {
        app.online_devices().is_empty().then_some(())
    })
    .await;
}

/// Eine Auflistung mit 20.000 Unterordnern und langen Namen ist größer als jede übliche Antwort
/// und kommt durch.
#[tokio::test]
async fn a_huge_listing_passes() {
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    add_laptop(&app).await;
    let mut agent = FakeAgent::connect(addr).await;
    let entry = |n: usize| {
        let name = format!("{n:0>250}");
        Entry {
            path: format!("/{}/{name}", "p".repeat(200)),
            name,
        }
    };
    let listing = AgentMessage::Listing {
        id: 0,
        result: Ok(Directory {
            path: "/".into(),
            parent: None,
            dirs: (0..20_000).map(entry).collect(),
            home: None,
            roots: vec!["/".into()],
        }),
    };
    assert!(serde_json::to_string(&listing).unwrap().len() > 12 * MIB);
    agent.send(&listing).await;
    assert!(!ended(&mut agent, Duration::from_secs(1)).await);
    agent.close().await;
}

/// Die erste Antwort auf ein richtig unterschriebenes `hello` eines unbekannten Geräts.
async fn answer(addr: SocketAddr, hello: Hello) -> (FakeAgent, ServerMessage) {
    let mut agent = FakeAgent::greet(addr, hello).await;
    let answer = agent.receive().await;
    (agent, answer)
}

/// Unbekannte füllen weder Datenbank noch Oberfläche mit überlangen Angaben über sich.
#[tokio::test]
async fn an_overlong_field_in_the_hello_is_rejected() {
    type Set = fn(&mut Hello, String);
    let fields: [(&str, usize, Set); 5] = [
        ("name", 255, |hello, text| hello.name = text),
        ("os", 32, |hello, text| hello.os = text),
        ("agent version", 64, |hello, text| {
            hello.agent_version = text;
        }),
        ("Syncthing version", 64, |hello, text| {
            hello.syncthing_version = text;
        }),
        ("Syncthing ID", 63, |hello, text| {
            hello.syncthing_id = DeviceId::new(text);
        }),
    ];
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    app.set_lan_pairing(true);
    for (field, max, set) in fields {
        // Nur eine gültige ID kommt durch; die übrigen Felder sind freier Text.
        let start = if field == "Syncthing ID" {
            SYNCTHING_ID
        } else {
            ""
        };
        let with = |length: usize| {
            let mut hello = laptop_hello();
            set(&mut hello, format!("{start:x<length$}"));
            hello
        };
        let (_agent, too_long) = answer(addr, with(max + 1)).await;
        let ServerMessage::Rejected { reason } = too_long else {
            panic!("{field} of {} bytes: {too_long:?}", max + 1);
        };
        assert!(reason.contains(field), "{field}: {reason}");
        assert!(app.waiting().is_empty(), "{field}");

        let (agent, longest) = answer(addr, with(max)).await;
        assert!(
            matches!(longest, ServerMessage::Waiting { .. }),
            "{field} of {max} bytes: {longest:?}"
        );
        agent.close().await;
        assert!(app.waiting().is_empty(), "{field}: still waiting");
    }
}

/// Mit dem gültigen Hello wird der Platz wieder frei: Wer noch keins geschickt hat, behält seinen,
/// auch wenn danach mehr Geräte ihr Hello schicken, als es Plätze gibt.
#[tokio::test]
async fn a_valid_hello_frees_the_place() {
    let dir = tempfile::tempdir().unwrap();
    let (_app, addr) = serve(dir.path()).await;
    let (mut slow, _) = FakeAgent::open(addr).await;
    for _ in 0..MAX_WITHOUT_HELLO + 1 {
        let (_agent, answer) = answer(addr, laptop_hello()).await;
        assert!(matches!(answer, ServerMessage::Rejected { .. }));
    }
    assert!(!ended(&mut slow, Duration::from_millis(500)).await);
}

/// Der Platz wird mit dem Hello frei, nicht erst am Ende der Sitzung: Wer noch keins geschickt hat,
/// behält seinen, auch wenn sich danach mehr Geräte verbinden und bleiben, als es Plätze gibt.
#[tokio::test]
async fn connected_agents_take_no_place_from_those_without_a_hello() {
    allow_many_connections();
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    add_laptop(&app).await;
    let (mut slow, _) = FakeAgent::open(addr).await;
    let mut connected = Vec::new();
    // In Gruppen, die alle Platz haben: Sonst verdrängen sie `slow` zu Recht, bevor sie ihr Hello
    // geschickt haben.
    while connected.len() <= MAX_WITHOUT_HELLO {
        let group = (0..32).map(|_| answer(addr, laptop_hello()));
        connected.extend(join_all(group).await);
    }
    for (_agent, answer) in &connected {
        assert!(matches!(answer, ServerMessage::Welcome { .. }));
    }
    assert!(!ended(&mut slow, Duration::from_millis(500)).await);
}
