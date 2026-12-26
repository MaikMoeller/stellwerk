//! Die zuletzt gemeldete Revision der Konfiguration.

/// Setzt die gemeldete Revision, aber nie zurück: Von zwei Änderungen, die sich überholen, kann die
/// spätere ihre schon gemeldet haben. Sagt, ob sie neu ist.
pub fn advance(reported: &mut u64, revision: u64) -> bool {
    let newer = revision > *reported;
    if newer {
        *reported = revision;
    }
    newer
}

#[cfg(test)]
mod tests {
    use super::advance;

    #[test]
    fn the_reported_revision_never_goes_back() {
        let mut reported = 78;
        assert!(advance(&mut reported, 80));
        assert!(!advance(&mut reported, 79), "overtaken by 80");
        assert_eq!(reported, 80);
        assert!(!advance(&mut reported, 80), "nothing new");
    }
}
