//! Verbindungen am WebSocket der Agenten, die noch kein gültiges Hello geschickt haben.
//!
//! Wer den Port erreicht, kann beliebig viele davon öffnen. Über der Grenze muss die älteste
//! weichen, nicht die neue: Sonst hielten wenige stumme Verbindungen jeden gekoppelten Agenten
//! draußen, denn wer er ist, zeigt erst sein Hello. Ein Agent schickt es sofort. Ihn
//! verdrängt nur, wer in dieser kurzen Zeit alle Plätze neu belegt.

use std::collections::BTreeMap;

use tokio::sync::oneshot;

/// So viele Verbindungen ohne gültiges Hello bleiben zugleich offen. Braucht das Hello 50 ms,
/// verdrängt einen Agenten erst, wer rund 2.500 Verbindungen je Sekunde öffnet. Mehr Plätze
/// hielten eine größere Flut aus, ließen Unbekannte aber auch mehr Speicher belegen: Jede darf
/// eine Nachricht bis `MAX_MESSAGE_SIZE` anfangen, zusammen 2 GiB, in mehreren Frames fast 5.
const MAX_ARRIVALS: usize = 128;

/// Ein Platz: die Nummer, um ihn wieder abzugeben, und das Ende, sobald eine neuere Verbindung
/// ihn braucht.
#[derive(Debug)]
pub struct Arrival {
    pub ticket: u64,
    pub displaced: oneshot::Receiver<()>,
}

/// Die Plätze nach Nummer, die älteste zuerst. Geht der Sender weg, endet die Verbindung.
#[derive(Debug, Default)]
pub struct Arrivals {
    open: BTreeMap<u64, oneshot::Sender<()>>,
    tickets: u64,
}

impl Arrivals {
    pub fn join(&mut self) -> Arrival {
        if self.open.len() >= MAX_ARRIVALS {
            self.open.pop_first();
        }
        self.tickets += 1;
        let (place, displaced) = oneshot::channel();
        self.open.insert(self.tickets, place);
        Arrival {
            ticket: self.tickets,
            displaced,
        }
    }

    pub fn leave(&mut self, ticket: u64) {
        self.open.remove(&ticket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_makes_room_only_when_all_places_are_taken() {
        let mut arrivals = Arrivals::default();
        let mut places: Vec<Arrival> = (0..MAX_ARRIVALS).map(|_| arrivals.join()).collect();
        arrivals.leave(places[3].ticket);
        places.remove(3);

        places.push(arrivals.join());
        assert!(places.iter_mut().all(|p| p.displaced.try_recv() == EMPTY));

        places.push(arrivals.join());
        assert_eq!(places[0].displaced.try_recv(), CLOSED);
        assert!(
            places[1..]
                .iter_mut()
                .all(|p| p.displaced.try_recv() == EMPTY)
        );
    }

    const EMPTY: Result<(), oneshot::error::TryRecvError> =
        Err(oneshot::error::TryRecvError::Empty);
    const CLOSED: Result<(), oneshot::error::TryRecvError> =
        Err(oneshot::error::TryRecvError::Closed);
}
