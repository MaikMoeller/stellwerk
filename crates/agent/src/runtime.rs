//! Die Tokio-Laufzeit beider Programme, mit einem Ende, das auf nichts Hängendes wartet.

use std::future::Future;
use std::time::Duration;

/// So lange darf nach dem Ende von `work` noch laufen, was gerade im Dateisystem liest.
const LEFTOVERS: Duration = Duration::from_secs(1);

/// Führt `work` aus. Ein Zugriff auf ein totes Netzlaufwerk (Ordnerauswahl, Suche) kehrt nie
/// zurück und lässt sich nicht abbrechen; `#[tokio::main]` wartete beim Abbau ohne Grenze auf
/// ihn. Der Agent hätte sein Syncthing schon gestoppt, der Prozess lebte weiter, und kein Dienst
/// startete ihn neu.
pub fn block_on<T>(work: impl Future<Output = T>) -> std::io::Result<T> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let result = runtime.block_on(work);
    runtime.shutdown_timeout(LEFTOVERS);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_that_never_answers_does_not_keep_the_process() {
        let (_never, answer) = std::sync::mpsc::channel::<()>();
        let (ended, end) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = block_on(async move {
                let (reading, reads) = tokio::sync::oneshot::channel();
                tokio::task::spawn_blocking(move || {
                    let _ = reading.send(());
                    let _ = answer.recv();
                });
                reads.await.unwrap();
                7
            });
            ended.send(result.unwrap()).unwrap();
        });
        assert_eq!(end.recv_timeout(Duration::from_secs(20)), Ok(7));
    }
}
