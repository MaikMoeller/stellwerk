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
use stellwerk_protocol::messages::{Applied, ApplyError};
use tokio::time::Instant;

use crate::local_ignores;

/// Die längste Pause zwischen Versuchen, die weiter scheitern: Jeder schreibt ins `agent.log`,
/// das niemand kürzt.
const RETRY_MAX: Duration = Duration::from_secs(3600);

/// Ein Anwenden, das läuft. Ein neuer Zustand bricht es nicht ab: Syncthing führt eine angefangene
/// Anfrage auch ohne Empfänger aus, und sie könnte nach denen des nächsten ankommen. Nur am Ende der
/// Sitzung ist das Warten begrenzt ([`Applying::settle`]).
struct Attempt {
    /// Dem Server melden, auch wenn die Fehler dieselben sind: ein neuer Zustand oder neue Listen.
    announce: bool,
    running: Pin<Box<dyn Future<Output = Applied> + Send>>,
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
    /// Die Listen beim letzten Versuch.
    lists: String,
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
            lists: String::new(),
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
            self.begin(local_ignores::read_lists(&self.lists_dir), true);
        }
    }

    /// Wendet den letzten Zustand erneut an, wenn sich eine Liste geändert hat oder nach einem
    /// Fehler die Pause um ist; regelmäßig aufzurufen.
    pub fn check(&mut self) {
        if self.state.is_none() || self.attempt.is_some() {
            return;
        }
        let lists = local_ignores::read_lists(&self.lists_dir);
        if lists != self.lists {
            tracing::info!("exclusion lists changed; applying them");
            self.begin(lists, true);
        } else if self.retry.is_some_and(|retry| Instant::now() >= retry.at) {
            tracing::info!("trying again to apply the desired state");
            self.begin(lists, false);
        }
    }

    /// `announce`: ein neuer Anlass, kein weiterer Versuch; die Pausen beginnen von vorn.
    fn begin(&mut self, lists: String, announce: bool) {
        let Some(state) = &self.state else { return };
        let state = with_lists(state, &lists);
        let syncthing = self.syncthing.clone();
        if announce {
            self.retry = None;
        }
        self.lists = lists;
        self.attempt = Some(Attempt {
            announce,
            running: Box::pin(async move { apply(&syncthing, &state).await }),
        });
    }

    /// Endet, wenn der laufende Versuch fertig ist; ohne einen nie. Für `select!`: Fallengelassen
    /// geht nichts verloren.
    pub async fn finished(&mut self) -> Finished {
        let Some(attempt) = &mut self.attempt else {
            return std::future::pending().await;
        };
        let applied = attempt.running.as_mut().await;
        let report = attempt.announce || !same_errors(&applied.errors, &self.reported);
        self.attempt = None;
        self.retry = (!applied.errors.is_empty()).then(|| self.next_retry());
        if report {
            self.reported.clone_from(&applied.errors);
        }
        if std::mem::take(&mut self.waiting) {
            self.begin(local_ignores::read_lists(&self.lists_dir), true);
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
    let errors = match stellwerk_engine::reconcile(syncthing, state).await {
        Ok(outcome) => outcome
            .failures
            .iter()
            .map(|failure| ApplyError {
                folder: failure.call.folder().map(str::to_string),
                message: failure.error.to_string(),
            })
            .collect(),
        Err(err) => vec![ApplyError {
            folder: None,
            message: err.to_string(),
        }],
    };
    tracing::info!(
        revision = state.revision,
        errors = errors.len(),
        "applied desired state"
    );
    Applied {
        revision: state.revision,
        errors,
    }
}

#[cfg(test)]
#[path = "applying_tests.rs"]
mod tests;
