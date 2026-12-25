//! Eine Änderung nach der anderen an den Dateien eines Ordners auf dem Hub. Prüfen und Ändern
//! gehören zusammen: Zwei Anfragen zugleich räumten sonst beide die aktuelle Datei weg, und nur
//! eine fände noch, was an ihre Stelle soll.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use tokio::task::JoinError;

#[derive(Debug, Default)]
pub struct FolderLocks {
    held: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl FolderLocks {
    fn of(&self, folder: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        // Was niemand mehr hält, muss sich niemand merken.
        held.retain(|_, lock| Arc::strong_count(lock) > 1);
        held.entry(folder.to_string()).or_default().clone()
    }

    /// Führt `work` aus, sobald keine andere Änderung am Ordner läuft. In einer eigenen Aufgabe:
    /// Bricht der Browser die Anfrage ab, läuft eine begonnene Änderung trotzdem zu Ende und hält
    /// die Sperre so lange.
    pub async fn run<T: Send + 'static>(
        &self,
        folder: &str,
        work: impl Future<Output = T> + Send + 'static,
    ) -> Result<T, JoinError> {
        let lock = self.of(folder);
        tokio::spawn(async move {
            let _held = lock.lock_owned().await;
            work.await
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::sync::oneshot;

    use super::*;

    #[tokio::test]
    async fn an_aborted_request_still_finishes_before_the_next() {
        let locks = Arc::new(FolderLocks::default());
        let log = Arc::new(Mutex::new(Vec::new()));
        let (started, running) = oneshot::channel();
        let (go_on, wait) = oneshot::channel::<()>();
        let first = tokio::spawn({
            let (locks, log) = (locks.clone(), log.clone());
            async move {
                let work = async move {
                    started.send(()).unwrap();
                    wait.await.unwrap();
                    log.lock().unwrap().push("first");
                };
                locks.run("a", work).await
            }
        });
        running.await.unwrap();
        first.abort();
        assert!(first.await.is_err());

        let second = locks.run("a", {
            let log = log.clone();
            async move { log.lock().unwrap().push("second") }
        });
        tokio::pin!(second);
        let early = tokio::time::timeout(Duration::from_millis(50), &mut second).await;
        assert!(early.is_err(), "the first one still runs");
        locks.run("b", async {}).await.unwrap();
        go_on.send(()).unwrap();
        second.await.unwrap();
        assert_eq!(*log.lock().unwrap(), ["first", "second"]);

        locks.run("c", async {}).await.unwrap();
        assert_eq!(locks.held.lock().unwrap().len(), 1, "only the last one");
    }
}
