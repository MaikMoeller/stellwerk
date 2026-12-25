//! Die Nachrichten auf der Leitung zur Zentrale: Rahmen lesen und schreiben.

use std::time::Duration;

use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use stellwerk_protocol::messages::{AgentMessage, ServerMessage};
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
pub type Sink = SplitSink<Socket, Message>;
pub type Stream = SplitStream<Socket>;

/// Die Leitung zur Zentrale, hinaus. Liest dort niemand mehr, füllt sich der Puffer, und das Senden hinge
/// ohne eigene Frist, bis TCP aufgibt: Solange laufen weder die Frist des Lesens noch die Pings.
pub struct Outgoing {
    sink: Sink,
    limit: Duration,
}

impl Outgoing {
    pub fn new(sink: Sink, limit: Duration) -> Self {
        Self { sink, limit }
    }

    pub async fn send(&mut self, message: &AgentMessage) -> anyhow::Result<()> {
        self.frame(Message::text(serde_json::to_string(message)?))
            .await
    }

    pub async fn frame(&mut self, frame: Message) -> anyhow::Result<()> {
        let seconds = self.limit.as_secs();
        tokio::time::timeout(self.limit, self.sink.send(frame))
            .await
            .map_err(|_| anyhow::anyhow!("the Zentrale took nothing for {seconds} s"))??;
        Ok(())
    }
}

/// One frame from the Zentrale, as far as the agent cares.
pub enum Frame {
    Message(ServerMessage),
    /// A pong, a ping or a message this agent cannot read; it still shows the link is alive.
    Other,
    Closed,
}

/// The next frame. Unreadable messages are skipped, so a newer Zentrale does not break an
/// older agent.
pub async fn next_frame(stream: &mut Stream) -> anyhow::Result<Frame> {
    Ok(match stream.next().await.transpose()? {
        None | Some(Message::Close(_)) => Frame::Closed,
        Some(Message::Text(text)) => match serde_json::from_str(&text) {
            Ok(message) => Frame::Message(message),
            Err(err) => {
                tracing::warn!(%err, "unreadable message from the Zentrale");
                Frame::Other
            }
        },
        Some(_) => Frame::Other,
    })
}

/// The next message from the Zentrale; `None` when the connection closed.
pub async fn receive(stream: &mut Stream) -> anyhow::Result<Option<ServerMessage>> {
    loop {
        match next_frame(stream).await? {
            Frame::Message(message) => return Ok(Some(message)),
            Frame::Other => {}
            Frame::Closed => return Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    /// Auch Windows nimmt nichts mehr an, sobald sein Puffer voll ist: Dann gilt die Frist des Sendens.
    #[tokio::test]
    async fn sending_to_a_zentrale_that_takes_nothing_has_a_limit() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let _unread = tokio_tungstenite::accept_async(stream).await.unwrap();
            tokio::time::sleep(Duration::from_secs(60)).await;
        });
        let (socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let (sink, _stream) = socket.split();
        let mut outgoing = Outgoing::new(sink, Duration::from_millis(400));
        let sending = async {
            loop {
                let frame = Message::text("f".repeat(16 << 20));
                if let Err(err) = outgoing.frame(frame).await {
                    return err;
                }
            }
        };
        let ended = tokio::time::timeout(Duration::from_secs(20), sending).await;
        let err = ended.expect("sending gave up").to_string();
        assert!(err.contains("took nothing"), "{err}");
    }
}
