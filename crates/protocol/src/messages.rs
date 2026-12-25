//! Messages on the agent's WebSocket to the Zentrale, JSON with a `type` field.
//!
//! 1. Zentrale → agent: [`ServerMessage::Challenge`] with a fresh nonce.
//! 2. Agent → Zentrale: [`AgentMessage::Hello`], signed over [`hello_payload`] (the nonce and
//!    every other field of the hello) with the agent's Ed25519 key; on first contact with the
//!    one-time enrollment code.
//! 3. Zentrale → agent: [`ServerMessage::Welcome`], then the full [`DesiredState`] now and
//!    after every change. A rejected agent gets [`ServerMessage::Rejected`] and the socket closes.
//!    An unknown agent without a code may instead get [`ServerMessage::Waiting`]: it stays
//!    connected until it is approved in the UI (then step 3 follows) or rejected.
//! 4. Agent → Zentrale: [`AgentMessage::Applied`] after each desired state, and
//!    [`AgentMessage::Status`] whenever its folders change, at most about once per second.
//! 5. Zentrale → agent, any time after the welcome: [`ServerMessage::Browse`] when the UI's
//!    folder picker opens a directory on the device; the agent answers with
//!    [`AgentMessage::Listing`] under the same `id`. Agents up to v0.1.5 skip it unanswered.
//! 6. Zentrale → agent, any time after the welcome: [`ServerMessage::Search`] when a script or
//!    assistant looks for a directory by name; the agent answers with [`AgentMessage::Matches`]
//!    under the same `id`. Agents up to v0.1.9 skip it unanswered.
//! 7. Zentrale → agent, only to agents that said they can ([`Status::can_explain`]):
//!    [`ServerMessage::OutOfSync`] when the UI asks why a folder is not complete, answered with
//!    [`AgentMessage::OutOfSyncFiles`]; [`ServerMessage::Revert`] to give up the changes made on
//!    the device in a folder that only receives, answered with [`AgentMessage::Reverted`].

use serde::{Deserialize, Serialize};

use crate::out_of_sync::{FolderFiles, Reverted};
use crate::status::FolderStatus;
use crate::{DesiredState, DeviceId};

/// Path of the agent's WebSocket on the Zentrale.
pub const AGENT_WS_PATH: &str = "/api/agent/ws";

/// The mDNS service type the Zentrale announces in the LAN. Its TXT record may carry `url`,
/// the address devices should use (e.g. behind a TLS proxy); without it they use the
/// announced address and port over plain HTTP.
pub const MDNS_SERVICE: &str = "_stellwerk._tcp.local.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ServerMessage {
    Challenge {
        nonce: String,
    },
    Welcome {
        device: String,
    },
    DesiredState(DesiredState),
    Rejected {
        reason: String,
    },
    /// The agent is unknown and came without a code: it waits for approval in the UI, where it
    /// shows up with this [`fingerprint`].
    Waiting {
        fingerprint: String,
    },
    /// List the subdirectories of `path` on the device: absolute, or empty for the home
    /// directory.
    Browse {
        id: u64,
        path: String,
    },
    /// Find the directories below `path` (absolute, or empty for the home directory) whose name
    /// contains every word of `query`.
    Search {
        id: u64,
        path: String,
        query: String,
    },
    /// Replace the agent with this release (`x.y.z`) and restart. Sent only to agents that said
    /// they can ([`Status::can_update`]).
    Update {
        id: u64,
        version: String,
    },
    /// List the files that keep `folder` (its engine ID) from being complete on the device: the
    /// given `paths` (what the hub counts as missing there) and what the device itself lacks or
    /// changed, at most `limit` in all.
    OutOfSync {
        id: u64,
        folder: String,
        paths: Vec<String>,
        limit: u32,
    },
    /// Give up the changes made on the device in `folder`, a folder that only receives: they
    /// are replaced by the version everyone else has, after a copy of each is put aside.
    Revert {
        id: u64,
        folder: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum AgentMessage {
    Hello(Hello),
    Applied(Applied),
    /// The state of every folder; sent on change, at most about once per second.
    Status(Status),
    /// The answer to the [`ServerMessage::Browse`] with this `id`.
    Listing {
        id: u64,
        result: Result<Directory, String>,
    },
    /// The answer to the [`ServerMessage::Search`] with this `id`.
    Matches {
        id: u64,
        result: Result<Matches, String>,
    },
    /// The answer to the [`ServerMessage::Update`] with this `id`: the new version is in place
    /// and the agent is about to restart, or why it is not.
    Updated {
        id: u64,
        result: Result<(), String>,
    },
    /// The answer to the [`ServerMessage::OutOfSync`] with this `id`.
    OutOfSyncFiles {
        id: u64,
        result: Result<FolderFiles, String>,
    },
    /// The answer to the [`ServerMessage::Revert`] with this `id`.
    Reverted {
        id: u64,
        result: Result<Reverted, String>,
    },
}

/// A directory on a device, as the folder picker shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    /// Absolute, as the device writes paths.
    pub path: String,
    /// `None` at a root of the file system.
    pub parent: Option<String>,
    /// The subdirectories, hidden ones left out, sorted by name.
    pub dirs: Vec<Entry>,
    /// Where the picker can jump to: the home directory and the roots of the file system
    /// (`/`, or the drives on Windows).
    pub home: Option<String>,
    pub roots: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub path: String,
}

/// Directories found by name on a device. Only names and paths of directories leave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matches {
    /// Where the search started, absolute.
    pub root: String,
    /// Shallower ones first; below a match nothing more is listed.
    pub dirs: Vec<Entry>,
    /// The search stopped early (too many matches, too deep, or out of time): there may be
    /// more.
    pub truncated: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub folders: Vec<FolderStatus>,
    /// The agent takes [`ServerMessage::Update`]; older agents and Windows do not.
    #[serde(default)]
    pub can_update: bool,
    /// The agent answers [`ServerMessage::OutOfSync`] and [`ServerMessage::Revert`]; older
    /// agents do not.
    #[serde(default)]
    pub can_explain: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Ed25519 public key, base64 (standard alphabet, padded).
    pub public_key: String,
    /// Signature of [`hello_payload`] for the received nonce and this hello, base64.
    pub signature: String,
    /// Only on first contact: the one-time code from "Pair device".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enrollment_code: Option<String>,
    /// The host name, suggested as the device name.
    pub name: String,
    /// Operating system as `std::env::consts::OS` names it.
    pub os: String,
    pub agent_version: String,
    pub syncthing_version: String,
    pub syncthing_id: DeviceId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Applied {
    pub revision: u64,
    /// What could not be applied; empty when everything went through.
    #[serde(default)]
    pub errors: Vec<ApplyError>,
    /// Ordner, in denen vorher andere Ausschlussmuster galten. Agenten bis v0.5.1 melden das nicht.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_ignores: Vec<ReplacedIgnores>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplacedIgnores {
    pub folder: String,
    /// Die Datei auf dem Gerät, in der die alten Muster jetzt stehen.
    pub kept: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApplyError {
    /// The folder the failed change was about, if it was about one.
    #[serde(default)]
    pub folder: Option<String>,
    pub message: String,
}

/// A short, readable fingerprint of an agent's public key (as sent in [`Hello`]): the first
/// 8 bytes of its SHA-256 in hex, e.g. `3F2A-91BC-04DE-77A1`. Agent and UI show it, so the
/// admin can check that the waiting device is the one in front of them.
pub fn fingerprint(public_key: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(public_key.as_bytes());
    digest[..8]
        .chunks(2)
        .map(|pair| format!("{:02X}{:02X}", pair[0], pair[1]))
        .collect::<Vec<_>>()
        .join("-")
}

/// What the agent signs: a fixed prefix that keeps the key from signing anything else (its
/// version keeps a signature over the nonce alone, as agents up to v0.1.1 made it, from
/// passing), the connection's nonce, and every field of the hello but the signature itself.
/// Over plain HTTP this keeps an on-path attacker from relaying a valid signature with its own
/// Syncthing ID or with the code moved into a hello of its own. Each field is length-prefixed
/// and a missing code is `~`, so no two hellos give the same bytes.
pub fn hello_payload(nonce: &str, hello: &Hello) -> Vec<u8> {
    let fields = [
        Some(nonce),
        Some(hello.public_key.as_str()),
        hello.enrollment_code.as_deref(),
        Some(hello.name.as_str()),
        Some(hello.os.as_str()),
        Some(hello.agent_version.as_str()),
        Some(hello.syncthing_version.as_str()),
        Some(hello.syncthing_id.as_str()),
    ];
    let mut payload = b"stellwerk-agent-auth-v2:".to_vec();
    for field in fields {
        match field {
            Some(value) => payload.extend(format!("{}:{value}", value.len()).bytes()),
            None => payload.push(b'~'),
        }
    }
    payload
}

#[cfg(test)]
#[path = "messages_tests.rs"]
mod tests;
