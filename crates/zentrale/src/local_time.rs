//! Die Zeitzone des Servers, wie das Hub-Syncthing sie sieht: Es läuft als Kind der Zentrale
//! mit derselben Umgebung und liest die Zone nach den Regeln von Go ([`go_zone`]), die die
//! Zentrale hier nachbildet. Gebraucht für die Zeit in den Namen von Konfliktkopien und
//! Versionen (#92).

use std::sync::OnceLock;

use jiff::Timestamp;
use jiff::tz::TimeZone;

/// Der Versatz der Ortszeit des Servers zu UTC in Sekunden zum Zeitpunkt `seconds`
/// (`stellwerk_engine::files::Offset`).
pub fn offset(seconds: i64) -> i64 {
    static ZONE: OnceLock<TimeZone> = OnceLock::new();
    offset_in(ZONE.get_or_init(server_zone), seconds)
}

/// Ohne `TZ` `/etc/localtime`, sonst wie Go `TZ` liest. Unter Windows beachtet Go `TZ` nicht.
fn server_zone() -> TimeZone {
    match std::env::var("TZ") {
        Ok(tz) if cfg!(unix) => go_zone(&tz),
        _ => TimeZone::system(),
    }
}

/// `TZ` nach Go (src/time/zoneinfo_unix.go, `initLocal`): leer heißt UTC, ein führender `:`
/// fällt weg, ein absoluter Pfad ist eine TZif-Datei, sonst ein Name der Zonendatenbank. Was
/// sich so nicht laden lässt, etwa eine POSIX-Regel wie `CET-1CEST,M3.5.0,M10.5.0/3`, ist für
/// Go UTC; jiff läse die Regel, und die Zeiten wichen um den Versatz ab.
fn go_zone(tz: &str) -> TimeZone {
    let tz = tz.strip_prefix(':').unwrap_or(tz);
    let loaded = if tz.is_empty() || tz == "UTC" {
        None
    } else if tz.starts_with('/') {
        std::fs::read(tz)
            .ok()
            .and_then(|data| TimeZone::tzif(tz, &data).ok())
    } else {
        TimeZone::get(tz).ok()
    };
    loaded.unwrap_or(TimeZone::UTC)
}

/// Der Versatz der Zone `zone` zu UTC in Sekunden; außerhalb des Bereichs von jiff 0.
pub fn offset_in(zone: &TimeZone, seconds: i64) -> i64 {
    Timestamp::from_second(seconds).map_or(0, |at| i64::from(zone.to_offset(at).seconds()))
}

// Unter Windows gibt es ohne gebündelte Zonendaten kein Europe/Berlin.
#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn the_offset_follows_daylight_saving_time() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        // 2026-12-21 09:30 UTC (MEZ) und 2026-07-01 08:30 UTC (MESZ).
        assert_eq!(offset_in(&berlin, 1_797_845_400), 3_600);
        assert_eq!(offset_in(&berlin, 1_782_894_600), 7_200);
        assert_eq!(offset_in(&TimeZone::UTC, 1_797_845_400), 0);
        assert_eq!(offset_in(&berlin, i64::MAX), 0);
    }

    #[test]
    fn tz_is_read_as_go_reads_it() {
        let winter = 1_797_845_400;
        for (tz, offset) in [
            ("Europe/Berlin", 3_600),
            (":Europe/Berlin", 3_600),
            ("/usr/share/zoneinfo/Europe/Berlin", 3_600),
            ("", 0),
            ("UTC", 0),
            ("CET-1CEST,M3.5.0,M10.5.0/3", 0),
            ("Nowhere/Atlantis", 0),
        ] {
            assert_eq!(offset_in(&go_zone(tz), winter), offset, "{tz:?}");
        }
    }
}
