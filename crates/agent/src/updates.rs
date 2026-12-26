//! Ob gerade ein Selbst-Update läuft oder die neue Version schon an ihrem Platz ist. Das gehört
//! keiner Sitzung: Bricht die Verbindung ab, läuft das Update weiter, und danach muss der Agent
//! enden, auch wenn niemand mehr auf die Antwort wartet. Sonst liefe der alte weiter, und unter
//! Windows scheiterte jedes weitere Update an seiner noch offenen Datei.

use std::future::Future;
use std::sync::Arc;

use tokio::sync::watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Running,
    Replaced,
}

#[derive(Debug, Clone)]
pub struct Updates(Arc<watch::Sender<State>>);

impl Default for Updates {
    fn default() -> Self {
        Self(Arc::new(watch::channel(State::Idle).0))
    }
}

/// Das laufende Update; endet es ohne [`Running::replaced`], ist das nächste möglich.
struct Running<'a>(&'a Updates);

impl Updates {
    /// Führt `update` aus, eins nach dem anderen: Zwei schrieben in dieselbe Datei. Gelang, worauf
    /// dieses wartete, ist nichts mehr zu tun; der Agent endet gleich.
    pub async fn run(
        &self,
        update: impl Future<Output = anyhow::Result<()>>,
    ) -> anyhow::Result<()> {
        let mut state = self.0.subscribe();
        while !self.change(State::Idle, State::Running) {
            // Scheitert nur ohne Sender, und den hält `self`.
            let ended = state.wait_for(|state| *state != State::Running).await;
            if ended.is_ok_and(|state| *state == State::Replaced) {
                return Ok(());
            }
        }
        let running = Running(self);
        update.await?;
        running.replaced();
        Ok(())
    }

    /// Endet, sobald die neue Version an ihrem Platz ist.
    pub async fn replaced(&self) {
        let mut state = self.0.subscribe();
        let _ = state.wait_for(|state| *state == State::Replaced).await;
    }

    fn change(&self, from: State, to: State) -> bool {
        self.0.send_if_modified(|state| {
            let changes = *state == from;
            if changes {
                *state = to;
            }
            changes
        })
    }
}

impl Running<'_> {
    fn replaced(self) {
        self.0.change(State::Running, State::Replaced);
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.change(State::Running, State::Idle);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn the_next_update_runs_after_a_failed_one_and_not_after_a_successful_one() {
        let updates = Updates::default();
        let failed = updates.run(async { anyhow::bail!("no network") }).await;
        assert!(failed.is_err());
        updates.run(async { Ok(()) }).await.unwrap();
        let again = updates.run(async { panic!("the agent is about to end") });
        again.await.unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn an_update_that_is_dropped_makes_room() {
        let updates = Updates::default();
        let hanging = updates.run(std::future::pending());
        let dropped = tokio::time::timeout(Duration::from_secs(1), hanging).await;
        assert!(dropped.is_err());
        updates.run(async { Ok(()) }).await.unwrap();
    }
}
