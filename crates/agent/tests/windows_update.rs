//! Self-update on Windows (#94) with the real programs from this build and a local release:
//! the windowless program is running, as under the task, while the update replaces it.
#![cfg(windows)]

use std::io::{Cursor, Write};
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};
use stellwerk_agent::update::{self, WINDOWS_EXES};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ASSET: &str = "stellwerk-agent-windows-x86_64.zip";

fn release_zip() -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (name, built) in [
        ("stellwerk-agent.exe", env!("CARGO_BIN_EXE_stellwerk-agent")),
        (
            "stellwerk-agent-background.exe",
            env!("CARGO_BIN_EXE_stellwerk-agent-background"),
        ),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(&std::fs::read(built).unwrap()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// Serves `files` by path over plain HTTP, 404 for the rest.
async fn release(files: Vec<(String, Vec<u8>)>) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut request = [0; 1024];
            let read = socket.read(&mut request).await.unwrap();
            let request = String::from_utf8_lossy(&request[..read]).into_owned();
            let path = request.split_whitespace().nth(1).unwrap_or_default();
            let file = files.iter().find(|(name, _)| name == path);
            let (status, body) =
                file.map_or(("404 Not Found", &[][..]), |(_, body)| ("200 OK", body));
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            socket.write_all(head.as_bytes()).await.unwrap();
            socket.write_all(body).await.unwrap();
        }
    });
    format!("http://{address}")
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// An installed agent whose programs are Windows' ping, the windowless one running.
fn installed(dir: &Path) -> std::process::Child {
    let ping = Path::new(&std::env::var("SystemRoot").unwrap()).join("System32\\PING.EXE");
    for name in WINDOWS_EXES {
        std::fs::copy(&ping, dir.join(name)).unwrap();
    }
    Command::new(dir.join("stellwerk-agent-background.exe"))
        .args(["-n", "120", "127.0.0.1"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap()
}

fn version_of(exe: &Path) -> String {
    let output = Command::new(exe).arg("--version").output().unwrap();
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[tokio::test]
async fn a_running_agent_is_replaced_by_the_release() {
    let dir = tempfile::tempdir().unwrap();
    let mut running = installed(dir.path());
    let zip = release_zip();
    let base = release(vec![
        (
            format!("/v{VERSION}/SHA256SUMS"),
            format!("{}  {ASSET}\n", sha256(&zip)).into_bytes(),
        ),
        (format!("/v{VERSION}/{ASSET}"), zip),
    ])
    .await;

    let exe = dir.path().join("stellwerk-agent-background.exe");
    update::install(&base, &exe, VERSION, ASSET).await.unwrap();
    let wanted = format!("stellwerk-agent {VERSION}");
    for name in WINDOWS_EXES {
        assert_eq!(version_of(&dir.path().join(name)), wanted, "{name}");
    }

    // The old program still runs from its new name; the next start removes it once it ended.
    let old = dir.path().join("stellwerk-agent-background.old.exe");
    update::windows::clean_up(dir.path());
    assert!(old.exists());
    running.kill().unwrap();
    running.wait().unwrap();
    update::windows::clean_up(dir.path());
    assert!(!old.exists());
}

#[tokio::test]
async fn a_changed_zip_leaves_the_running_agent_alone() {
    let dir = tempfile::tempdir().unwrap();
    let mut running = installed(dir.path());
    let zip = release_zip();
    let base = release(vec![
        (
            format!("/v{VERSION}/SHA256SUMS"),
            format!("{}  {ASSET}\n", sha256(b"another zip")).into_bytes(),
        ),
        (format!("/v{VERSION}/{ASSET}"), zip),
    ])
    .await;

    let exe = dir.path().join("stellwerk-agent-background.exe");
    let error = update::install(&base, &exe, VERSION, ASSET)
        .await
        .unwrap_err();
    assert!(format!("{error:#}").contains("checksum"), "{error:#}");
    let ping =
        std::fs::read(Path::new(&std::env::var("SystemRoot").unwrap()).join("System32\\PING.EXE"))
            .unwrap();
    for name in WINDOWS_EXES {
        assert_eq!(
            std::fs::read(dir.path().join(name)).unwrap(),
            ping,
            "{name}"
        );
    }
    running.kill().unwrap();
    running.wait().unwrap();
}
