//! Telling someone else when something needs attention: a small JSON per event, sent by POST to
//! an address of the admin's choice (`STELLWERK_WEBHOOK_URL`), e.g. ntfy, Gotify or a script
//! that writes a mail. Sent for new conflicts, an error applying the configuration on a device, a
//! folder that stopped ([`crate::stopped`]), a device that has been away longer than
//! [`Settings::away`], once per absence, many files deleted at once, and a server whose disk is
//! nearly full ([`crate::disk`]).
//!
//! Sending never holds anything up: each notice goes out in its own task, and a receiver that
//! does not answer only shows up in the log.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::Serialize;
use stellwerk_protocol::Versioning;

use crate::app::App;
use crate::model::Config;
use crate::store::now;

/// How long one notice may take before it is given up.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// Agenten verbinden sich spätestens nach 30 s neu, nach einer Ablehnung nach 60 s; Syncthing auf
/// einem Handy versucht es alle 20 s (lib/config/optionsconfiguration.go, `ReconnectIntervalS`).
const FIRST_CHECK: Duration = Duration::from_secs(5 * 60);

#[derive(Debug, Clone)]
pub struct Settings {
    /// Where the notices go; `http` or `https`.
    pub url: reqwest::Url,
    /// A device offline for this long is reported, once until it is back.
    pub away: Duration,
    /// Wie lange nach dem Start zum ersten Mal geprüft wird: Bis dahin haben sich die Geräte
    /// wieder verbunden, die liefen, solange die Zentrale stand.
    pub first_check: Duration,
    /// How often absences are checked.
    pub check_every: Duration,
}

impl Settings {
    /// Settings for `url`, checked to be an `http` or `https` address.
    pub fn new(url: &str, away: Duration) -> anyhow::Result<Self> {
        // Ohne die Adresse selbst: Sie kann ein Token enthalten, und der Fehler landet im Log.
        let url = reqwest::Url::parse(url)
            .map_err(|err| anyhow::anyhow!("the webhook address is not a valid URL: {err}"))?;
        anyhow::ensure!(
            matches!(url.scheme(), "http" | "https"),
            "webhook address must start with http:// or https://"
        );
        Ok(Self {
            url,
            away,
            first_check: FIRST_CHECK,
            check_every: Duration::from_secs(60),
        })
    }
}

#[derive(Debug, Clone)]
pub struct Webhook {
    settings: Settings,
    client: reqwest::Client,
}

/// What happened, as the receiver gets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// A new conflict on the hub; `text` is the original's path.
    Conflict,
    /// Many new conflicts in one folder at once; `text` is how many.
    #[serde(rename = "conflict")]
    Conflicts,
    /// A device could not apply part of the configuration, or a folder stopped on it or on the
    /// server (then without a device); `text` is the error.
    Error,
    /// A device has been offline longer than the set time; see `lastSeen`.
    Away,
    /// A device deleted many files at once; `text` is how many.
    Deleted,
    /// The server's disk is nearly full; `text` says how much is left.
    Space,
}

/// The JSON body of a notice. Names of devices and folders, never file contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub event: Event,
    /// Unix seconds.
    pub at: i64,
    /// The device's name, if a device is involved.
    pub device: Option<String>,
    /// The folder's name, if a folder is involved.
    pub folder: Option<String>,
    pub text: String,
    /// For `away`: when the device was last connected, Unix seconds.
    pub last_seen: Option<i64>,
    /// One sentence to show as it is.
    pub message: String,
}

impl Webhook {
    pub fn new(settings: Settings) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(SEND_TIMEOUT)
            .redirect(keeping_the_notice())
            .build()?;
        Ok(Self { settings, client })
    }

    /// Sends `notice` in the background.
    pub fn send(&self, notice: Notice) {
        let request = self.client.post(self.settings.url.clone()).json(&notice);
        tokio::spawn(async move {
            match request
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
            {
                Ok(answer) if answer.status().is_redirection() => {
                    let status = answer.status();
                    tracing::warn!(event = ?notice.event, %status, "webhook failed: the receiver redirects; set the address it redirects to");
                }
                Ok(_) => tracing::debug!(event = ?notice.event, "webhook sent"),
                Err(err) => {
                    tracing::warn!(event = ?notice.event, err = %without_url(&err), "webhook failed");
                }
            }
        });
    }
}

/// So vielen Weiterleitungen folgt eine Meldung höchstens.
const MAX_REDIRECTS: usize = 5;

/// Folgt nur 307 und 308: Bei 301 bis 303 wird aus dem POST ein GET ohne Inhalt (reqwest,
/// `redirect.rs`), und die Meldung ginge still verloren.
fn keeping_the_notice() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        let keeps = matches!(attempt.status().as_u16(), 307 | 308);
        if keeps && attempt.previous().len() <= MAX_REDIRECTS {
            attempt.follow()
        } else {
            attempt.stop()
        }
    })
}

/// The error without the address, which may carry a token in its path or query.
fn without_url(err: &reqwest::Error) -> String {
    match err.status() {
        Some(status) => format!("receiver answered {status}"),
        None if err.is_timeout() => "receiver did not answer in time".to_string(),
        None if err.is_connect() => "receiver not reachable".to_string(),
        None => "request failed".to_string(),
    }
}

/// Turns notices on and starts checking for absent devices; the task runs until aborted.
pub fn enable(app: &App, settings: Settings) -> anyhow::Result<tokio::task::JoinHandle<()>> {
    let webhook = Webhook::new(settings.clone())?;
    app.set_webhook(webhook);
    let app = app.clone();
    Ok(tokio::spawn(watch_away(app, settings)))
}

/// Reports what happened, if a webhook is set; names come from the current config.
pub async fn notify(
    app: &App,
    event: Event,
    device_id: Option<&str>,
    folder_id: Option<&str>,
    text: &str,
) {
    let Some(webhook) = app.webhook() else { return };
    let config = match app.store().config().await {
        Ok(config) => config,
        Err(err) => {
            tracing::warn!(%err, "webhook: could not read the configuration");
            return;
        }
    };
    let device = device_id.and_then(|id| device_name(&config, id));
    let folder = folder_id.and_then(|id| config.folders.iter().find(|f| f.id == id));
    let versions = folder.is_some_and(|f| f.versioning != Versioning::None);
    let folder = folder.map(|f| f.label.clone());
    let message = match event {
        Event::Conflict => format!(
            "Conflict in {}: {text}",
            folder.as_deref().unwrap_or("a folder")
        ),
        Event::Conflicts => format!(
            "{text} new conflicts in {}",
            folder.as_deref().unwrap_or("a folder")
        ),
        Event::Error => {
            let unnamed = device_id.map_or("The server", |_| "A device");
            let place = device.as_deref().unwrap_or(unnamed);
            match &folder {
                Some(folder) => format!("{place}, {folder}: {text}"),
                None => format!("{place}: {text}"),
            }
        }
        Event::Deleted => deleted_message(device.as_deref(), folder.as_deref(), text, versions),
        Event::Away | Event::Space => text.to_string(),
    };
    webhook.send(Notice {
        event,
        at: now(),
        device,
        folder,
        text: text.to_string(),
        last_seen: None,
        message,
    });
}

fn deleted_message(
    device: Option<&str>,
    folder: Option<&str>,
    count: &str,
    versions: bool,
) -> String {
    let rest = if versions {
        "the server keeps their versions"
    } else {
        "the folder keeps no versions"
    };
    format!(
        "{} deleted {count} files in {}; {rest}",
        device.unwrap_or("A device"),
        folder.unwrap_or("a folder")
    )
}

fn device_name(config: &Config, id: &str) -> Option<String> {
    config
        .devices
        .iter()
        .find(|d| d.id == id)
        .map(|d| d.name.clone())
}

/// Approved devices offline for at least `away`, as (id, name, last seen).
pub fn away_devices(
    config: &Config,
    online: &BTreeSet<String>,
    now: i64,
    away: Duration,
) -> Vec<(String, String, i64)> {
    let away = i64::try_from(away.as_secs()).unwrap_or(i64::MAX);
    config
        .devices
        .iter()
        .filter(|d| d.approved && !online.contains(&d.id))
        .filter_map(|d| d.last_seen.map(|seen| (d, seen)))
        .filter(|(_, seen)| now.saturating_sub(*seen) >= away)
        .map(|(d, seen)| (d.id.clone(), d.name.clone(), seen))
        .collect()
}

/// After [`Settings::first_check`], then every [`Settings::check_every`]: reports each device that is newly away, and forgets it once
/// it is back, so the next absence is reported again. A restart reports long absences anew.
async fn watch_away(app: App, settings: Settings) {
    let mut reported = BTreeSet::new();
    tokio::time::sleep(settings.first_check).await;
    loop {
        match app.store().config().await {
            Ok(config) => {
                let online = app.online_everywhere(&config).into_keys().collect();
                let away = away_devices(&config, &online, now(), settings.away);
                reported.retain(|id| away.iter().any(|(away_id, _, _)| away_id == id));
                for (id, name, seen) in away {
                    if reported.insert(id) {
                        report_away(&app, name, seen);
                    }
                }
            }
            Err(err) => tracing::warn!(%err, "webhook: could not read the configuration"),
        }
        tokio::time::sleep(settings.check_every).await;
    }
}

fn report_away(app: &App, name: String, last_seen: i64) {
    let Some(webhook) = app.webhook() else { return };
    let hours = now().saturating_sub(last_seen) / 3600;
    webhook.send(Notice {
        event: Event::Away,
        at: now(),
        message: format!("{name} has not been connected for {hours} hours"),
        device: Some(name),
        folder: None,
        text: String::new(),
        last_seen: Some(last_seen),
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Device, DeviceKind};

    #[test]
    fn deleted_files_are_only_called_kept_where_the_folder_keeps_versions() {
        let message = |versions| deleted_message(Some("Laptop"), Some("Fotos"), "120", versions);
        assert_eq!(
            message(true),
            "Laptop deleted 120 files in Fotos; the server keeps their versions"
        );
        assert_eq!(
            message(false),
            "Laptop deleted 120 files in Fotos; the folder keeps no versions"
        );
    }

    fn device(id: &str, approved: bool, last_seen: Option<i64>) -> Device {
        Device {
            id: id.to_string(),
            name: format!("{id}-pc"),
            kind: DeviceKind::Desktop,
            os: "linux".to_string(),
            public_key: String::new(),
            syncthing_id: String::new(),
            agent_version: String::new(),
            syncthing_version: String::new(),
            approved,
            created_at: 0,
            last_seen,
            applied_rev: None,
            managed: true,
        }
    }

    #[test]
    fn only_approved_devices_offline_for_the_set_time_are_away() {
        let config = Config {
            revision: 1,
            devices: vec![
                device("long", true, Some(0)),
                device("short", true, Some(1_000)),
                device("online", true, Some(0)),
                device("blocked", false, Some(0)),
                device("never", true, None),
            ],
            folders: vec![],
            shares: vec![],
        };
        let online = BTreeSet::from(["online".to_string()]);
        let away = away_devices(&config, &online, 3_600, Duration::from_secs(3_600));
        assert_eq!(away, vec![("long".into(), "long-pc".into(), 0)]);
    }

    #[test]
    fn only_web_addresses_are_accepted() {
        let away = Duration::from_secs(60);
        assert!(Settings::new("https://ntfy.sh/stellwerk", away).is_ok());
        assert!(Settings::new("ftp://example.org", away).is_err());
        assert!(Settings::new("not an address", away).is_err());
    }

    #[test]
    fn a_notice_is_small_camel_case_json() {
        let notice = Notice {
            event: Event::Away,
            at: 5,
            device: Some("laptop".into()),
            folder: None,
            text: String::new(),
            last_seen: Some(1),
            message: "laptop has not been connected for 72 hours".into(),
        };
        let json = serde_json::to_value(&notice).unwrap();
        assert_eq!(json["event"], "away");
        assert_eq!(json["lastSeen"], 1);
        assert_eq!(json["folder"], serde_json::Value::Null);
    }

    /// Die Adresse kann ein Token enthalten; die Fehlermeldung landet im Log.
    #[test]
    fn an_unreadable_address_is_not_repeated_in_the_error() {
        for url in [
            "https://[ntfy.sh/geheim",
            "ntfy.sh/geheim",
            "ftp://x/geheim",
        ] {
            let error = Settings::new(url, Duration::from_secs(60)).unwrap_err();
            assert!(!format!("{error:#}").contains("geheim"), "{error:#}");
        }
    }
}
