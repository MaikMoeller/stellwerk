//! The running monitor against a stand-in for Syncthing that counts what it is asked.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};

use super::*;

#[derive(Clone, Default)]
struct Fake {
    /// Path and query of every request, in order.
    asked: Arc<Mutex<Vec<String>>>,
    /// The events kept per mask, from the first request for it on (lib/api/api.go, `getEventSub`).
    kept: Arc<Mutex<BTreeMap<String, Kept>>>,
    /// The next request that starts with this fails.
    fails: Arc<Mutex<Option<&'static str>>>,
    /// The folder that changes while the first snapshot reads the last one.
    changes_early: Option<&'static str>,
}

#[derive(Default)]
struct Kept {
    last_id: u64,
    events: Vec<Value>,
}

/// lib/api/api.go, `EventSubBufferSize`
const BUFFER: usize = 1000;

impl Fake {
    async fn start(&self) -> Client {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let fake = self.clone();
        tokio::spawn(async move {
            while let Ok((socket, _)) = listener.accept().await {
                let fake = fake.clone();
                tokio::spawn(async move { fake.answer(socket).await });
            }
        });
        Client::new(url.parse().unwrap(), "key")
    }

    async fn answer(&self, mut socket: TcpStream) {
        let mut request = [0; 2048];
        let read = socket.read(&mut request).await.unwrap_or(0);
        let head = String::from_utf8_lossy(&request[..read]).into_owned();
        let Some(asked) = head.split(' ').nth(1) else {
            return;
        };
        self.asked.lock().unwrap().push(asked.to_string());
        let body = if asked.starts_with("/rest/events") {
            self.next_events(asked).await
        } else {
            if let Some(folder) = self.changes_early
                && asked.starts_with(SMALL)
                && self.count(SMALL) == 1
            {
                self.happens("StateChanged", json!({ "folder": folder }));
            }
            reply(asked)
        };
        let body = body.to_string();
        let failed = self
            .fails
            .lock()
            .unwrap()
            .take_if(|f| asked.starts_with(*f));
        let status = failed.map_or("200 OK", |_| "500 Internal Server Error");
        let answer = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = socket.write_all(answer.as_bytes()).await;
    }

    async fn next_events(&self, asked: &str) -> Value {
        let url: reqwest::Url = format!("http://fake{asked}").parse().unwrap();
        let query: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        let since: u64 = query["since"].parse().unwrap();
        let until = Instant::now() + Duration::from_secs(query["timeout"].parse().unwrap());
        loop {
            let found: Vec<Value> = {
                let mut kept = self.kept.lock().unwrap();
                let mask = kept.entry(query["events"].clone()).or_default();
                let new = |e: &&Value| e["id"].as_u64().unwrap() > since;
                mask.events.iter().filter(new).cloned().collect()
            };
            if !found.is_empty() || Instant::now() >= until {
                return found.into();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }

    fn happens(&self, kind: &str, data: Value) {
        for (mask, kept) in self.kept.lock().unwrap().iter_mut() {
            if mask.contains(kind) {
                kept.last_id += 1;
                let event = json!({ "id": kept.last_id, "type": kind, "data": data });
                kept.events.push(event);
                let dropped = kept.events.len().saturating_sub(BUFFER);
                kept.events.drain(..dropped);
            }
        }
    }

    /// Syncthing drops an event that a subscriber does not take in time, but counts it
    /// (lib/events/events.go, `sendEvent`).
    fn drops_an_event(&self) {
        for kept in self.kept.lock().unwrap().values_mut() {
            kept.last_id += 1;
        }
    }

    fn count(&self, part: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|path| path.contains(part)).count()
    }

    async fn wait_for(&self, part: &str, count: usize) {
        let reached = async {
            while self.count(part) < count {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), reached)
            .await
            .unwrap_or_else(|_| panic!("{part} asked {} times", self.count(part)));
    }
}

fn reply(asked: &str) -> Value {
    let devices = json!([{ "deviceID": "HUB" }, { "deviceID": "LAPTOP" }]);
    match asked.split('?').next().unwrap() {
        "/rest/config" => json!({
            "folders": [
                { "id": "big", "label": "", "path": "/big", "type": "sendreceive", "devices": devices },
                { "id": "small", "label": "", "path": "/small", "type": "sendreceive", "devices": devices },
            ],
            "devices": [],
        }),
        "/rest/system/status" => json!({ "myID": "HUB" }),
        "/rest/system/connections" => json!({ "connections": {} }),
        "/rest/db/status" => json!({ "state": "idle", "globalFiles": 1 }),
        "/rest/db/completion" => json!({ "completion": 100, "remoteState": "valid" }),
        _ => json!({}),
    }
}

const BIG: &str = "/rest/db/completion?folder=big";
const SMALL: &str = "/rest/db/completion?folder=small";

type Changes = mpsc::UnboundedReceiver<Vec<RemoteChange>>;

async fn watch_fake(fake: &Fake) -> (watch::Receiver<Snapshot>, Changes) {
    let client = fake.start().await;
    let (snapshots, shown) = watch::channel(Snapshot::default());
    let (changes, arrived) = mpsc::unbounded_channel();
    let options = Options { completion: true };
    tokio::spawn(run(client, options, snapshots, Some(changes)));
    fake.wait_for(SMALL, 1).await;
    fake.wait_for("events=StateChanged", 1).await;
    fake.wait_for("events=RemoteChangeDetected", 1).await;
    (shown, arrived)
}

#[tokio::test]
async fn an_event_of_one_folder_leaves_the_others_unread() {
    let fake = Fake::default();
    let (shown, _changes) = watch_fake(&fake).await;
    fake.happens("LocalIndexUpdated", json!({ "folder": "small" }));
    fake.wait_for(SMALL, 2).await;
    fake.happens("StateChanged", json!({ "folder": "small", "to": "idle" }));
    fake.wait_for(SMALL, 3).await;

    assert_eq!(fake.count(BIG), 1);
    assert_eq!(fake.count("/rest/db/status?folder=big"), 1);
    let snapshot = shown.borrow();
    let folders: Vec<_> = snapshot.folders.iter().map(|f| f.folder.as_str()).collect();
    assert_eq!(folders, ["big", "small"]);
    assert_eq!(snapshot.completion.len(), 2);
}

#[tokio::test]
async fn an_event_without_a_folder_reads_everything() {
    let fake = Fake::default();
    let (_shown, _changes) = watch_fake(&fake).await;
    fake.happens("DeviceConnected", json!({ "id": "LAPTOP" }));
    fake.wait_for(BIG, 2).await;
}

/// Bei 50 Geräten in 200 Ordnern dauert alles zu lesen Sekunden: Kommt oder geht ein Gerät, zählt nur
/// seins, und wer nur anklopft, ändert an den Ordnern nichts.
#[tokio::test]
async fn an_event_of_one_device_reads_only_how_far_that_device_is() {
    let fake = Fake::default();
    let (shown, _changes) = watch_fake(&fake).await;
    fake.happens("PendingDevicesChanged", json!({ "added": [] }));
    fake.wait_for("/rest/cluster/pending/devices", 2).await;
    fake.happens("DeviceDisconnected", json!({ "id": "PHONE" }));
    fake.wait_for("/rest/cluster/pending/devices", 3).await;
    assert_eq!((fake.count(BIG), fake.count(SMALL)), (1, 1));

    fake.happens("ClusterConfigReceived", json!({ "device": "LAPTOP" }));
    fake.wait_for(SMALL, 2).await;
    assert_eq!(fake.count(BIG), 2);
    assert_eq!(fake.count("/rest/db/status"), 2, "the folders stay as read");
    assert_eq!(shown.borrow().completion.len(), 2);

    fake.happens("ConfigSaved", json!({ "version": 37 }));
    fake.wait_for("/rest/db/status", 4).await;
}

#[tokio::test]
async fn a_change_during_the_first_snapshot_is_read() {
    let fake = Fake {
        changes_early: Some("big"),
        ..Fake::default()
    };
    let (_shown, _changes) = watch_fake(&fake).await;
    fake.wait_for(BIG, 2).await;
}

#[tokio::test]
async fn events_that_fell_out_of_the_buffer_make_it_read_everything() {
    let fake = Fake::default();
    let (_shown, _changes) = watch_fake(&fake).await;
    fake.happens("StateChanged", json!({ "folder": "big" }));
    for _ in 0..BUFFER {
        fake.happens("LocalIndexUpdated", json!({ "folder": "small" }));
    }
    fake.wait_for(BIG, 2).await;
}

#[tokio::test]
async fn an_event_missing_between_others_makes_it_read_everything() {
    let fake = Fake::default();
    let (_shown, _changes) = watch_fake(&fake).await;
    // Without an await in between, both arrive in one answer.
    fake.happens("StateChanged", json!({ "folder": "small" }));
    fake.drops_an_event();
    fake.happens("StateChanged", json!({ "folder": "small" }));
    fake.wait_for(BIG, 2).await;
}

#[tokio::test]
async fn a_failed_read_is_made_up_for_with_the_next_event() {
    let fake = Fake::default();
    let (_shown, _changes) = watch_fake(&fake).await;
    *fake.fails.lock().unwrap() = Some(BIG);
    fake.happens("StateChanged", json!({ "folder": "big" }));
    fake.wait_for(BIG, 2).await;
    fake.happens("StateChanged", json!({ "folder": "small" }));
    fake.wait_for(BIG, 3).await;
}

/// Syncthing keeps the last 1000 events of a mask; a burst must not wait for the snapshots.
#[tokio::test]
async fn remote_changes_arrive_without_waiting_for_a_snapshot() {
    let fake = Fake::default();
    let (_shown, mut changes) = watch_fake(&fake).await;
    let start = tokio::time::Instant::now();
    for _ in 1..=5 {
        let data = json!({ "folder": "small", "path": "a", "modifiedBy": "X" });
        fake.happens("RemoteChangeDetected", data);
        changes.recv().await.unwrap();
    }
    assert!(start.elapsed() < THROTTLE, "took {:?}", start.elapsed());
    assert_eq!(fake.count(SMALL), 1, "a remote change alone reads nothing");
}

#[tokio::test(start_paused = true)]
async fn waiting_for_events_ends_with_the_next_full_read() {
    let full_at = Instant::now();
    assert_eq!(wait_secs(full_at), 30);
    tokio::time::advance(Duration::from_secs(20)).await;
    assert_eq!(wait_secs(full_at), 10);
    tokio::time::advance(Duration::from_secs(20)).await;
    assert_eq!(wait_secs(full_at), 0);
}
