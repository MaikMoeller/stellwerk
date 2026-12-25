//! Updating the agent when the UI asks: the release of the Zentrale's version replaces this
//! binary, and the service manager starts the new one. On Windows the release is a zip with both
//! programs ([`WINDOWS_EXES`]); Windows locks a running program, but lets it be renamed, so the
//! running files move aside as `*.old.exe`. The previous version stays next to the new one until
//! that has proved itself ([`crate::trial`]).
//!
//! The Zentrale only names a version. The file comes from the project's GitHub release over
//! HTTPS, the same place and checksums as `installer/install.sh`, so a compromised Zentrale can
//! ask for a genuine newer release but cannot hand a device a program of its own.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use sha2::{Digest, Sha256};

use crate::trial::{self, Me};

const RELEASES: &str = "https://github.com/Speicherstadt/stellwerk/releases/download";

/// For the whole update. Below the Zentrale's `UPDATE_TIMEOUT`, so one that hangs is reported in
/// time; without an end the agent would refuse every further update until it restarts.
const TIME_LIMIT: Duration = Duration::from_secs(170);

/// Whether this agent can update itself.
pub const SUPPORTED: bool = cfg!(any(unix, windows));

/// The two programs in the Windows release zip, as the installer puts them side by side: the
/// console one and the windowless one the task starts.
pub const WINDOWS_EXES: [&str; 2] = ["stellwerk-agent.exe", "stellwerk-agent-background.exe"];

/// `x.y.z` as numbers; anything else is not a version this agent installs, which also keeps
/// what the Zentrale sends out of the download address.
fn parse(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|part| {
        (!part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse().ok())
            .flatten()
    });
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

/// Only forward: an older release may have flaws fixed since.
fn check_newer(wanted: &str, current: &str) -> anyhow::Result<()> {
    let parsed = parse(wanted).with_context(|| format!("not a version: {wanted:?}"))?;
    let installed = parse(current).with_context(|| format!("not a version: {current:?}"))?;
    anyhow::ensure!(parsed > installed, "{wanted} is not newer than {current}");
    Ok(())
}

/// The release file for this platform, named as in `installer/install.sh` and, for Windows, in
/// `.github/workflows/agents.yml`.
fn asset(os: &str, arch: &str) -> anyhow::Result<String> {
    match (os, arch) {
        ("linux" | "macos", "x86_64" | "aarch64") => Ok(format!("stellwerk-agent-{os}-{arch}")),
        ("windows", "x86_64") => Ok("stellwerk-agent-windows-x86_64.zip".to_string()),
        ("linux" | "macos" | "windows", _) => anyhow::bail!("no release for {arch}"),
        _ => anyhow::bail!("no self-update on {os}"),
    }
}

/// The checksum of `name` in a `SHA256SUMS` file.
fn checksum<'a>(sums: &'a str, name: &str) -> anyhow::Result<&'a str> {
    sums.lines()
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(_, file)| file.trim_start().trim_start_matches('*') == name)
        .map(|(sum, _)| sum)
        .with_context(|| format!("{name} is not in SHA256SUMS"))
}

fn verify(binary: &[u8], expected: &str) -> anyhow::Result<()> {
    let actual = Sha256::digest(binary)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    anyhow::ensure!(
        actual.eq_ignore_ascii_case(expected),
        "the checksum of the download does not match"
    );
    Ok(())
}

/// The running binary. After an earlier update replaced the file, Linux reports the path with
/// " (deleted)" appended; the file there now is the one to replace.
pub fn current_exe() -> anyhow::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(
        match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
            Some(path) => PathBuf::from(path),
            None => exe,
        },
    )
}

/// Schreibt ein Programm so, dass es nach einem Stromausfall nicht leer unter seinem Namen steht.
async fn write_program(path: &Path, contents: Vec<u8>) -> anyhow::Result<()> {
    let file = path.to_path_buf();
    let written = tokio::task::spawn_blocking(move || {
        use std::io::Write;
        let mut file = std::fs::File::create(file)?;
        file.write_all(&contents)?;
        file.sync_all()
    });
    written
        .await?
        .with_context(|| format!("writing {}", path.display()))
}

/// Wo die vorige Version unter Linux und macOS liegt, solange die neue auf Probe läuft.
fn previous(exe: &Path) -> PathBuf {
    exe.with_extension("previous")
}

/// Hält die laufende Version fest. Ohne sie gibt es keinen Rückfall, aber das Update geht weiter.
fn keep_previous(exe: &Path) {
    let previous = previous(exe);
    let _ = std::fs::remove_file(&previous);
    let kept =
        std::fs::hard_link(exe, &previous).or_else(|_| std::fs::copy(exe, &previous).map(|_| ()));
    if let Err(err) = kept {
        tracing::warn!(%err, "cannot keep the previous version");
    }
}

/// Puts `binary` in place of `exe` if it runs and reports `version`; anything else changes
/// nothing. The rename is atomic, and the running process keeps its old file until it exits.
async fn replace(exe: &Path, binary: &[u8], version: &str) -> anyhow::Result<()> {
    let new = exe.with_extension("new");
    write_program(&new, binary.to_vec()).await?;
    let checked = check(&new, version).await;
    if checked.is_err() {
        let _ = tokio::fs::remove_file(&new).await;
    }
    checked?;
    keep_previous(exe);
    // Ohne `await`: Läuft gerade jetzt die Frist ab, ist beides getan oder nichts.
    std::fs::rename(&new, exe)?;
    Ok(())
}

/// Ein Programm, das ein anderer Thread gerade in diesem Moment startet, erbt für einen Augenblick
/// die Datei, die eben noch zum Schreiben offen war, und Linux führt sie so lange nicht aus.
const BUSY_TRIES: usize = 20;

async fn version_output(new: &Path) -> std::io::Result<std::process::Output> {
    let mut command = tokio::process::Command::new(new);
    command.arg("--version").kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(crate::service::NO_WINDOW);
    for _ in 1..BUSY_TRIES {
        match command.output().await {
            Err(err) if err.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            done => return done,
        }
    }
    command.output().await
}

async fn check(new: &Path, version: &str) -> anyhow::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(new, std::fs::Permissions::from_mode(0o755)).await?;
    }
    let output = version_output(new)
        .await
        .context("the download does not run")?;
    let text = String::from_utf8_lossy(&output.stdout);
    anyhow::ensure!(
        output.status.success() && text.trim() == format!("stellwerk-agent {version}"),
        "the download is not agent {version}: {}",
        text.trim()
    );
    Ok(())
}

async fn fetch(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    let bytes = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .with_context(|| format!("downloading {url}"))?
        .bytes()
        .await
        .with_context(|| format!("downloading {url}"))?;
    Ok(bytes.to_vec())
}

/// Downloads `version` from `releases`, checks it and replaces `exe`; for a zip, the programs in
/// [`WINDOWS_EXES`] next to `exe`. `releases` is a parameter for the tests' local release.
pub async fn install(releases: &str, exe: &Path, version: &str, asset: &str) -> anyhow::Result<()> {
    install_within(TIME_LIMIT, releases, exe, version, asset).await
}

async fn install_within(
    limit: Duration,
    releases: &str,
    exe: &Path,
    version: &str,
    asset: &str,
) -> anyhow::Result<()> {
    tokio::time::timeout(limit, download_and_replace(releases, exe, version, asset))
        .await
        .unwrap_or_else(|_| {
            let _ = std::fs::remove_file(exe.with_extension("new"));
            anyhow::bail!("the update took longer than {} s", limit.as_secs())
        })
}

async fn download_and_replace(
    releases: &str,
    exe: &Path,
    version: &str,
    asset: &str,
) -> anyhow::Result<()> {
    let base = format!("{}/v{version}", releases.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let sums = fetch(&client, &format!("{base}/SHA256SUMS")).await?;
    let sums = String::from_utf8(sums).context("SHA256SUMS is not text")?;
    let expected = checksum(&sums, asset)?;
    let binary = fetch(&client, &format!("{base}/{asset}")).await?;
    verify(&binary, expected)?;
    if asset.ends_with(".zip") {
        let dir = exe.parent().context("the agent has no directory")?;
        windows::replace_all(dir, windows::unzip(&binary)?, version).await
    } else {
        replace(exe, &binary, version).await
    }
}

/// Replaces this agent with `version`; the caller then exits so that the service restarts it.
pub async fn to(version: &str, data_dir: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(SUPPORTED, "no self-update on this platform");
    check_newer(version, env!("CARGO_PKG_VERSION"))?;
    let asset = asset(std::env::consts::OS, std::env::consts::ARCH)?;
    let me = Me::current()?;
    trial::expect(data_dir, &me, version)?;
    install(RELEASES, &me.exe, version, &asset)
        .await
        .inspect_err(|_| trial::withdraw(data_dir))
}

/// Entfernt die Reste früherer Updates neben `exe`, wenn keine Version auf Probe läuft. Nur unter
/// Windows: Anderswo bleiben keine, und eine Datei dieses Namens gehörte jemand anderem.
pub fn clean_up(exe: &Path) {
    if cfg!(windows) {
        remove_previous(exe);
    }
}

/// Entfernt die vorige Version; was unter Windows noch läuft, bleibt bis zum nächsten Start.
pub fn remove_previous(exe: &Path) {
    let _ = std::fs::remove_file(previous(exe));
    if let Some(dir) = exe.parent() {
        windows::clean_up(dir);
    }
}

/// Stellt die vorige Version wieder an ihren Platz.
pub fn go_back(exe: &Path) -> anyhow::Result<()> {
    if cfg!(windows) {
        windows::go_back(exe.parent().context("the agent has no directory")?)
    } else {
        let previous = previous(exe);
        std::fs::rename(&previous, exe).with_context(|| format!("restoring {}", previous.display()))
    }
}

#[path = "update_windows.rs"]
pub mod windows;

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
