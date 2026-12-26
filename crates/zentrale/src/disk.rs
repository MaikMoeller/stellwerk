//! Der Platz auf dem Laufwerk des Hubs. Wird er knapp, sagt es die Zentrale, solange noch etwas
//! geht: Ist er ganz weg, nimmt der Hub keine Änderung mehr an, und kein Gerät bekommt mehr etwas.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::app::App;
use crate::mcp::human_bytes;
use crate::store::now;
use crate::webhook::{self, Event};

/// Wie oft nachgesehen wird.
pub const CHECK_EVERY: Duration = Duration::from_secs(60);
/// Knapp ist weniger als ein Zehntel des Laufwerks, bei großen Laufwerken weniger als so viel.
const LOW_AT_MOST: u64 = 20_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Space {
    /// So viel ein Benutzer ohne Root noch schreiben darf.
    pub free: u64,
    pub total: u64,
}

impl Space {
    fn low_below(self) -> u64 {
        (self.total / 10).min(LOW_AT_MOST)
    }

    pub fn is_low(self) -> bool {
        self.free < self.low_below()
    }

    /// Wieder genug, mit etwas Abstand: Sonst käme an der Grenze eine Warnung nach der anderen.
    fn has_recovered(self) -> bool {
        self.free >= self.low_below() / 4 * 5
    }
}

/// Der Platz für das Verzeichnis, neben der Laufzeit gemessen: Ein Netzlaufwerk, das nicht
/// antwortet, hielte sonst auch alle anderen Anfragen auf.
pub async fn space(path: impl Into<PathBuf>) -> Option<Space> {
    let path = path.into();
    let measured = tokio::task::spawn_blocking(move || measure(&path)).await;
    measured.ok().flatten()
}

#[cfg(unix)]
fn measure(path: &Path) -> Option<Space> {
    let stats = rustix::fs::statvfs(path).ok()?;
    Some(Space {
        free: stats.f_bavail.saturating_mul(stats.f_frsize),
        total: stats.f_blocks.saturating_mul(stats.f_frsize),
    })
}

/// Ohne `unsafe` gibt es unter Windows keinen Weg dahin; die Zentrale läuft dort nicht.
#[cfg(not(unix))]
fn measure(_path: &Path) -> Option<Space> {
    None
}

/// Was nach einer Messung gilt: ob die Warnung steht, und ob sie jetzt hinausgeht.
fn next(warned: bool, space: Space) -> (bool, bool) {
    if warned {
        (!space.has_recovered(), false)
    } else {
        (space.is_low(), space.is_low())
    }
}

/// Sieht jetzt und dann immer nach `every` nach; meldet knappen Platz einmal, bis er wieder reicht.
pub async fn watch(app: App, every: Duration) {
    let mut warned = false;
    loop {
        if let Some(space) = space(&app.hub().folders_dir).await {
            let (still, tell) = next(warned, space);
            warned = still;
            if tell {
                warn(&app, space.free).await;
            }
        }
        tokio::time::sleep(every).await;
    }
}

async fn warn(app: &App, free: u64) {
    let _ = app
        .store()
        .add_event(now(), None, None, "space", &free.to_string())
        .await;
    app.tick();
    let text = format!("Only {} free on the server", human_bytes(free));
    webhook::notify(app, Event::Space, None, None, &text).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1_000_000_000;

    fn space_of(free: u64, total: u64) -> Space {
        Space { free, total }
    }

    #[test]
    fn a_tenth_is_low_and_on_a_large_drive_20_gb() {
        assert!(space_of(3 * GB, 40 * GB).is_low());
        assert!(!space_of(4 * GB, 40 * GB).is_low());
        assert!(space_of(19 * GB, 4_000 * GB).is_low());
        assert!(!space_of(21 * GB, 4_000 * GB).is_low());
    }

    #[test]
    fn low_space_is_told_once_until_there_is_enough_again() {
        let of = |free| space_of(free * GB, 1_000 * GB);
        assert_eq!(next(false, of(100)), (false, false));
        assert_eq!(next(false, of(19)), (true, true));
        assert_eq!(next(true, of(5)), (true, false));
        assert_eq!(next(true, of(21)), (true, false), "just above the limit");
        assert_eq!(next(true, of(25)), (false, false));
    }

    #[cfg(unix)]
    #[test]
    fn the_space_is_known_on_unix() {
        let tmp = tempfile::tempdir().unwrap();
        let space = measure(tmp.path()).unwrap();
        assert!(space.total > 0 && space.free <= space.total);
    }
}
