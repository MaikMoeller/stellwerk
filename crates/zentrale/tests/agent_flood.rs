//! Angriff auf die Grenze für Verbindungen ohne Hello (`docs/security.md`, „Limits on the agents'
//! WebSocket“): Wer laufend neue öffnet, darf keinen gekoppelten Agenten aussperren.

mod common;

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use common::fake_agent::{FakeAgent, add_laptop, key, laptop_hello, serve};
use ed25519_dalek::Signer;
use futures_util::{SinkExt, StreamExt};
use stellwerk_protocol::messages::{
    AGENT_WS_PATH, AgentMessage, Hello, ServerMessage, hello_payload,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

/// So lange braucht das Hello eines echten Agenten nach der Aufgabe: ein Weg hin und zurück im
/// Mobilfunk oder von weit her.
const ROUND_TRIP: Duration = Duration::from_millis(50);
/// Der Angreifer öffnet 16 Verbindungen je 25 ms, also 640 je Sekunde, und hält nur die letzten.
const BURST: usize = 16;
const BURST_EVERY: Duration = Duration::from_millis(25);
const HELD: usize = 32;
/// Weniger je Sekunde hätte auch 16 Plätze nicht in [`ROUND_TRIP`] neu belegt: Dann sagt der Test
/// nichts aus.
const MIN_PER_SECOND: f64 = 320.0;

/// Eine Verbindung ohne Hello, so billig wie möglich; `None`, wenn die Zentrale sie nicht annimmt.
async fn silent(addr: SocketAddr) -> Option<TcpStream> {
    let mut socket = TcpStream::connect(addr).await.ok()?;
    let request = format!(
        "GET {AGENT_WS_PATH} HTTP/1.1\r\nHost: {addr}\r\nConnection: Upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
    );
    socket.write_all(request.as_bytes()).await.ok()?;
    let mut answer = [0; 12];
    socket.read_exact(&mut answer).await.ok()?;
    (&answer == b"HTTP/1.1 101").then_some(socket)
}

async fn flood(addr: SocketAddr, opened: Arc<AtomicUsize>) {
    let mut held = VecDeque::new();
    let mut tick = tokio::time::interval(BURST_EVERY);
    loop {
        tick.tick().await;
        let burst: Vec<_> = (0..BURST).map(|_| tokio::spawn(silent(addr))).collect();
        for socket in burst {
            if let Some(socket) = socket.await.unwrap() {
                opened.fetch_add(1, Ordering::Relaxed);
                held.push_back(socket);
            }
        }
        while held.len() > HELD {
            held.pop_front();
        }
    }
}

/// Ein Versuch des gekoppelten Agenten: ob die Zentrale ihn einlässt.
async fn gets_in(addr: SocketAddr) -> bool {
    let url = format!("ws://{addr}{AGENT_WS_PATH}");
    let Ok((socket, _)) = tokio_tungstenite::connect_async(url).await else {
        return false;
    };
    let mut agent = FakeAgent(socket);
    while let Some(Ok(message)) = agent.0.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        match serde_json::from_str(&text).unwrap() {
            ServerMessage::Challenge { nonce } => {
                tokio::time::sleep(ROUND_TRIP).await;
                let hello = laptop_hello();
                let signature = key().sign(&hello_payload(&nonce, &hello)).to_bytes();
                let signature = BASE64.encode(signature);
                let hello = AgentMessage::Hello(Hello { signature, ..hello });
                let text = serde_json::to_string(&hello).unwrap();
                if agent.0.send(Message::Text(text.into())).await.is_err() {
                    return false;
                }
            }
            ServerMessage::Welcome { .. } => return true,
            other => panic!("{other:?}"),
        }
    }
    false
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stream_of_new_connections_keeps_no_paired_agent_out() {
    const ATTEMPTS: usize = 20;
    let dir = tempfile::tempdir().unwrap();
    let (app, addr) = serve(dir.path()).await;
    add_laptop(&app).await;
    assert!(gets_in(addr).await, "without an attacker");

    let opened = Arc::new(AtomicUsize::new(0));
    let start = Instant::now();
    let attacker = tokio::spawn(flood(addr, opened.clone()));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut admitted = 0;
    for _ in 0..ATTEMPTS {
        admitted += usize::from(gets_in(addr).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let per_second = opened.load(Ordering::Relaxed) as f64 / start.elapsed().as_secs_f64();
    attacker.abort();
    println!("{per_second:.0} connections per second");
    assert!(
        per_second > MIN_PER_SECOND,
        "the attacker opened only {per_second:.0} connections per second"
    );
    assert!(
        admitted >= ATTEMPTS / 2,
        "the paired agent got in only {admitted} of {ATTEMPTS} times"
    );
}
