//! Neue Ordner, deren Einrichtung unterwegs abbrach.

use super::*;

/// Wo auch immer der letzte Abgleich endete: Der nächste startet den Ordner, erst nach seinen
/// Mustern und ohne ihn noch einmal anzulegen. Und solange er wartet, unterscheidet er sich auch
/// ohne `paused` vom Soll, sonst ließe ihn eine Version bis v0.5.1 stehen.
#[test]
fn a_folder_left_waiting_is_started_by_the_next_plan() {
    let state = desired(
        &[HUB],
        vec![folder("fotos", FolderMode::SendReceive, &[HUB])],
    );
    let calls = plan(&fresh(), &state).unwrap();
    for done in 3..calls.len() {
        let left = simulate(fresh(), &calls[..done]);
        let mut seen_by_older = left.config.folders[0].clone();
        assert!(seen_by_older.paused);
        seen_by_older.paused = false;
        assert!(!same_folder(
            &seen_by_older,
            &folder_config(ME, &state.folders[0])
        ));

        let (next, after) = apply_twice(left, &state);
        assert!(
            matches!(&next[..], [ApiCall::SetIgnores { .. }, ApiCall::StartFolder(f)]
                if !f.paused && shared_with(f) == [HUB, ME]),
            "{next:?}"
        );
        assert_eq!(after, []);
    }
}
