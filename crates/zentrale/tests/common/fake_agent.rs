//! Ein nachgestellter Agent an einer Zentrale ohne Syncthing.

use std::net::SocketAddr;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ed25519_dalek::{Signer, SigningKey};
use futures_util::{SinkExt, StreamExt};
use stellwerk_protocol::DeviceId;
use stellwerk_protocol::messages::{
    AGENT_WS_PATH, AgentMessage, Hello, ServerMessage, hello_payload,
};
use stellwerk_zentrale::app::App;
use stellwerk_zentrale::model::DeviceKind;
use stellwerk_zentrale::server::router;
use stellwerk_zentrale::store::{NewDevice, now};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

use super::app_without_syncthing;

pub const SYNCTHING_ID: &str = "P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI-MGL3BXN-PQ6W5BM-TBBZ4TJ-XZWICQ2";

/// Eine Zentrale mit der Datenbank in `dir`, ohne Syncthing dahinter.
pub async fn serve(dir: &Path) -> (App, SocketAddr) {
    let app = app_without_syncthing(dir, "http://127.0.0.1:9").await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, router(app.clone())).into_future());
    (app, addr)
}

pub fn key() -> SigningKey {
    SigningKey::from_bytes(&[7; 32])
}

pub fn public_key() -> String {
    BASE64.encode(key().verifying_key().as_bytes())
}

pub async fn add_laptop(app: &App) -> String {
    let device = NewDevice {
        name: "laptop".into(),
        kind: DeviceKind::Laptop,
        os: "linux".into(),
        public_key: public_key(),
        syncthing_id: SYNCTHING_ID.into(),
        agent_version: "0.2.1".into(),
        syncthing_version: "v2.2.0".into(),
    };
    app.store().add_device(device, now()).await.unwrap().id
}

/// Was der Laptop über sich sagt, noch ohne Unterschrift.
pub fn laptop_hello() -> Hello {
    Hello {
        public_key: public_key(),
        signature: String::new(),
        enrollment_code: None,
        name: "laptop".into(),
        os: "linux".into(),
        agent_version: "0.2.1".into(),
        syncthing_version: "v2.2.0".into(),
        syncthing_id: DeviceId::new(SYNCTHING_ID),
    }
}

/// Der Agent des Laptops, so weit er hier gebraucht wird.
pub struct FakeAgent(pub WebSocketStream<MaybeTlsStream<TcpStream>>);

impl FakeAgent {
    /// Verbindet sich und wartet, bis der Soll-Zustand da ist.
    pub async fn connect(addr: SocketAddr) -> Self {
        let mut agent = Self::greet(addr, laptop_hello()).await;
        while !matches!(agent.receive().await, ServerMessage::DesiredState(_)) {}
        agent
    }

    /// Verbindet sich und schickt `hello`, mit [`key`] unterschrieben.
    pub async fn greet(addr: SocketAddr, hello: Hello) -> Self {
        let (mut agent, nonce) = Self::open(addr).await;
        let signature = key().sign(&hello_payload(&nonce, &hello)).to_bytes();
        let signature = BASE64.encode(signature);
        agent
            .send(&AgentMessage::Hello(Hello { signature, ..hello }))
            .await;
        agent
    }

    /// Verbindet sich nur; dazu die Nonce, die ein Hello unterschreiben müsste.
    pub async fn open(addr: SocketAddr) -> (Self, String) {
        let url = format!("ws://{addr}{AGENT_WS_PATH}");
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let mut agent = Self(socket);
        let ServerMessage::Challenge { nonce } = agent.receive().await else {
            panic!("expected the challenge");
        };
        (agent, nonce)
    }

    pub async fn send(&mut self, message: &AgentMessage) {
        let text = serde_json::to_string(message).unwrap();
        self.0.send(Message::Text(text.into())).await.unwrap();
    }

    pub async fn receive(&mut self) -> ServerMessage {
        loop {
            if let Message::Text(text) = self.0.next().await.unwrap().unwrap() {
                return serde_json::from_str(&text).unwrap();
            }
        }
    }

    /// Trennt die Verbindung und wartet, bis die Zentrale die Sitzung beendet hat: Sie schließt
    /// das TCP erst danach.
    pub async fn close(mut self) {
        let _ = self.0.close(None).await;
        while let Some(Ok(_)) = self.0.next().await {}
    }
}
