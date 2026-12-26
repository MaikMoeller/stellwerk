//! Bringt das eigene Syncthing neben der Sitzung auf den Soll-Zustand: den neuesten von der
//! Zentrale, erneut mit geänderten Listen aus `ignore.d/`, und nach Fehlern wieder mit wachsender
//! Pause, denn die Zentrale schickt denselben Zustand kein zweites Mal.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::time::Duration;

use stellwerk_engine::Client;
use stellwerk_engine::home::home_dir;
use stellwerk_protocol::DesiredState;
use stellwerk_protocol::messages::{Applied, ApplyError, ReplacedIgnores};
use tokio::time::Instant;

use crate::local_ignores;

/// Die längste Pause zwischen Versuchen, die weiter scheitern: Jeder schreibt ins `agent.log`,
/// das niemand kürzt.
const RETRY_MAX: Duration = Duration::from_secs(3600);

/// Zwischen zwei Lesungen der Listen, die gleich ausfallen müssen, damit sie gelten: Ein Programm,
/// das seine Liste erst leert und dann schreibt, ist dazwischen fertig.
const SETTLE: Duration = Duration::from_millis(500);

/// So oft wird vor dem ersten Anwenden gelesen, bis zwei Lesungen gleich sind.
const READS: usize = 10;

/// So lange darf das Auflösen der Ordnerpfade dauern; auf einem toten Netzlaufwerk endet es nie.
const RESOLVE_LIMIT: Duration = Duration::from_secs(30);

/// Ein Anwenden, das läuft. Ein neuer Zustand bricht es nicht ab: Syncthing führt eine angefangene
/// Anfrage auch ohne Empfänger aus, und sie könnte nach denen des nächsten ankommen. Nur am Ende der
/// Sitzung ist das Warten begrenzt ([`Applying::settle`]).
struct Attempt {
    /// Dem Server melden, auch wenn die Fehler dieselben sind: ein neuer Zustand oder neue Listen.
    announce: bool,
    running: Pin<Box<dyn Future<Output = Outcome> + Send>>,
}

/// Woher ein Versuch die Listen nimmt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lists {
    /// Frisch gelesen: Mit dem neuen Zustand kann ein Ordner kommen, dessen Ausschlüsse eben erst
    /// dazukamen, und ohne sie würde er gleich eingelesen.
    Read,
    /// Die geltenden, wenn diese Sitzung schon welche hat.
    Known,
}

/// Was ein Versuch ergab, und die Listen, mit denen er lief; `None`: nicht lesbar.
struct Outcome {
    applied: Applied,
    lists: Option<String>,
}

#[derive(Clone, Copy)]
struct Retry {
    at: Instant,
    pause: Duration,
}

/// Was ein Versuch ergab, und ob der Server es noch nicht weiß.
pub struct Finished {
    pub applied: Applied,
    pub report: bool,
}

pub struct Applying {
    syncthing: Client,
    lists_dir: PathBuf,
    first_pause: Duration,
    /// Der neueste Soll-Zustand dieser Sitzung.
    state: Option<DesiredState>,
    /// Er kam, während noch ein Versuch lief.
    waiting: bool,
    /// Die Listen, die gelten; `None`, solange diese Sitzung sie noch nicht lesen konnte.
    lists: Option<String>,
    /// Geänderte Listen, einmal gelesen: Sie gelten, wenn die nächste Lesung gleich ist.
    changed: Option<String>,
    /// Warum die Listen zuletzt nicht lesbar waren; nur einmal im Log.
    unreadable: Option<String>,
    attempt: Option<Attempt>,
    retry: Option<Retry>,
    /// Die Fehler, die der Server kennt.
    reported: Vec<ApplyError>,
}

impl Applying {
    /// `first_pause` liegt zwischen einem gescheiterten Versuch und dem ersten weiteren.
    pub fn new(syncthing: Client, data_dir: &Path, first_pause: Duration) -> Self {
        Self {
            syncthing,
            lists_dir: local_ignores::dir(data_dir),
            first_pause,
            state: None,
            waiting: false,
            lists: None,
            changed: None,
            unreadable: None,
            attempt: None,
            retry: None,
            reported: Vec::new(),
        }
    }

    pub fn syncthing(&self) -> &Client {
        &self.syncthing
    }

    /// Ein neuer Soll-Zustand: sofort anwenden, oder nach dem Versuch, der gerade läuft.
    pub fn desire(&mut self, state: DesiredState) {
        self.state = Some(state);
        self.waiting = self.attempt.is_some();
        if !self.waiting {
            self.begin(true, Lists::Read);
        }
    }

    /// Wendet den letzten Zustand erneut an, wenn sich eine Liste geändert hat oder nach einem
    /// Fehler die Pause um ist; regelmäßig aufzurufen.
    pub fn check(&mut self) {
        if self.state.is_none() || self.attempt.is_some() {
            return;
        }
        if self.lists_changed() {
            tracing::info!("exclusion lists changed; applying them");
            self.begin(true, Lists::Known);
        } else if self.lists_readable_again()
            || self.retry.is_some_and(|retry| Instant::now() >= retry.at)
        {
            tracing::info!("trying again to apply the desired state");
            self.begin(false, Lists::Known);
        }
    }

    /// Liest die Listen und übernimmt geänderte, sobald zwei Lesungen gleich ausfallen. Sind sie
    /// nicht lesbar, gelten die letzten weiter: Ohne sie würden die ausgenommenen Dateien
    /// synchronisiert.
    fn lists_changed(&mut self) -> bool {
        let lists = match local_ignores::read_lists(&self.lists_dir) {
            Ok(lists) => lists,
            Err(err) => {
                let reason = format!("{err:#}");
                if self.unreadable.as_ref() != Some(&reason) {
                    tracing::warn!("keeping the exclusions as they are: {reason}");
                }
                self.unreadable = Some(reason);
                self.changed = None;
                return false;
            }
        };
        self.unreadable = None;
        if self.lists.is_none() || self.lists.as_ref() == Some(&lists) {
            self.changed = None;
            return false;
        }
        if self.changed.as_ref() == Some(&lists) {
            self.changed = None;
            self.lists = Some(lists);
            return true;
        }
        self.changed = Some(lists);
        false
    }

    /// Der erste Versuch scheiterte an den Listen, und jetzt lassen sie sich lesen; er wartet
    /// selbst, bis sie sich nicht mehr ändern.
    fn lists_readable_again(&self) -> bool {
        self.lists.is_none() && self.unreadable.is_none()
    }

    /// `announce`: ein neuer Anlass, kein weiterer Versuch; die Pausen beginnen von vorn.
    fn begin(&mut self, announce: bool, lists: Lists) {
        let Some(state) = self.state.clone() else {
            return;
        };
        if announce {
            self.retry = None;
        }
        let syncthing = self.syncthing.clone();
        let known = self.lists.clone();
        let dir = self.lists_dir.clone();
        self.attempt = Some(Attempt {
            announce,
            running: Box::pin(attempt(syncthing, state, known, lists, dir)),
        });
    }

    /// Endet, wenn der laufende Versuch fertig ist; ohne einen nie. Für `select!`: Fallengelassen
    /// geht nichts verloren.
    pub async fn finished(&mut self) -> Finished {
        let Some(attempt) = &mut self.attempt else {
            return std::future::pending().await;
        };
        let Outcome { applied, lists } = attempt.running.as_mut().await;
        let report = attempt.announce
            || !applied.replaced_ignores.is_empty()
            || !same_errors(&applied.errors, &self.reported);
        self.attempt = None;
        self.lists = lists;
        self.retry = (!applied.errors.is_empty()).then(|| self.next_retry());
        if report {
            self.reported.clone_from(&applied.errors);
        }
        if std::mem::take(&mut self.waiting) {
            self.begin(true, Lists::Read);
        }
        Finished { applied, report }
    }

    fn next_retry(&self) -> Retry {
        let pause = self
            .retry
            .map_or(self.first_pause, |last| (last.pause * 2).min(RETRY_MAX));
        Retry {
            at: Instant::now() + pause,
            pause,
        }
    }

    /// Lässt den laufenden Versuch zu Ende gehen, höchstens `limit` lang: Die nächste Sitzung
    /// wendet ihren Zustand sonst an, während von diesem noch Anfragen unterwegs sind.
    pub async fn settle(mut self, limit: Duration) {
        if let Some(attempt) = self.attempt.take() {
            let _ = tokio::time::timeout(limit, attempt.running).await;
        }
    }
}

/// Dieselben Fehler, gleich in welcher Reihenfolge.
fn same_errors(a: &[ApplyError], b: &[ApplyError]) -> bool {
    a.iter().all(|error| b.contains(error)) && b.iter().all(|error| a.contains(error))
}

/// Ein Versuch. Sind die Listen gerade nicht lesbar, gelten die der Sitzung weiter; ohne lesbare
/// Listen und ohne bekannte ändert er nichts und meldet das: Syncthing behält die Muster von vorher.
async fn attempt(
    syncthing: Client,
    state: DesiredState,
    known: Option<String>,
    from: Lists,
    dir: PathBuf,
) -> Outcome {
    let lists = match known {
        Some(lists) if from == Lists::Known => Ok(lists),
        known => settled_lists(&dir, known.as_deref()).await.or_else(|err| {
            known
                .inspect(|_| tracing::warn!("keeping the exclusions as they are: {err:#}"))
                .ok_or(err)
        }),
    };
    let lists = match lists {
        Ok(lists) => lists,
        Err(err) => {
            return Outcome {
                applied: failed(state.revision, format!("exclusion lists: {err:#}")),
                lists: None,
            };
        }
    };
    let applied = match resolved(state.clone(), lists.clone()).await {
        Ok(state) => apply(&syncthing, &state).await,
        Err(message) => failed(state.revision, message),
    };
    Outcome {
        applied,
        lists: Some(lists),
    }
}

/// Die Listen, zweimal gleich gelesen; `known` ist schon eine Lesung.
async fn settled_lists(dir: &Path, known: Option<&str>) -> anyhow::Result<String> {
    let mut last = local_ignores::read_lists(dir)?;
    if known == Some(&last) || !dir.exists() {
        return Ok(last);
    }
    for _ in 1..READS {
        tokio::time::sleep(SETTLE).await;
        let lists = local_ignores::read_lists(dir)?;
        if lists == last {
            return Ok(lists);
        }
        last = lists;
    }
    anyhow::bail!("{} keeps changing", dir.display())
}

/// Ein Versuch, der nicht bis zu Syncthing kam.
fn failed(revision: u64, message: String) -> Applied {
    tracing::warn!("{message}");
    let folder = None;
    Applied {
        revision,
        errors: vec![ApplyError { folder, message }],
        replaced_ignores: Vec::new(),
    }
}

/// [`with_lists`] neben der Laufzeit: Es löst Pfade im Dateisystem auf, und eins, das nicht
/// antwortet, darf den Agenten nicht anhalten.
async fn resolved(state: DesiredState, lists: String) -> Result<DesiredState, String> {
    if local_ignores::paths(&lists).is_empty() {
        return Ok(state);
    }
    let resolving = tokio::task::spawn_blocking(move || with_lists(&state, &lists));
    match tokio::time::timeout(RESOLVE_LIMIT, resolving).await {
        Ok(state) => state.map_err(|err| err.to_string()),
        Err(_) => Err("exclusion lists: a folder's file system does not answer".into()),
    }
}

/// The desired state with the exclusions of other programs on this device added.
fn with_lists(state: &DesiredState, lists: &str) -> DesiredState {
    local_ignores::merge_with(
        state,
        &local_ignores::paths(lists),
        home_dir().as_deref(),
        local_ignores::real,
    )
}

/// Reconciles the local Syncthing; whatever fails becomes an error in the report.
async fn apply(syncthing: &Client, state: &DesiredState) -> Applied {
    let outcome = match stellwerk_engine::reconcile(syncthing, state).await {
        Ok(outcome) => outcome,
        Err(err) => return failed(state.revision, err.to_string()),
    };
    let errors: Vec<_> = outcome
        .failures
        .iter()
        .map(|failure| ApplyError {
            folder: failure.call.folder().map(str::to_string),
            message: failure.error.to_string(),
        })
        .collect();
    let replaced_ignores = outcome
        .kept_ignores
        .into_iter()
        .map(|kept| ReplacedIgnores {
            folder: kept.folder,
            kept: kept.path.to_string_lossy().into_owned(),
        })
        .collect();
    tracing::info!(
        revision = state.revision,
        errors = errors.len(),
        "applied desired state"
    );
    Applied {
        revision: state.revision,
        errors,
        replaced_ignores,
    }
}

#[cfg(test)]
#[path = "applying_tests.rs"]
mod tests;
