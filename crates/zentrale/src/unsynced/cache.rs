//! The last answer per folder for a few seconds: opening a directory asks again, and every
//! question would otherwise ask the hub once and every device's agent once more. One question
//! per folder runs at a time; the others wait for its answer.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{ColumnView, Counts, Entry, ServerView};

/// How long an answer stays fresh, as long as the configuration does not change.
pub const FRESH: Duration = Duration::from_secs(10);

/// Everything the page shows of a folder, gathered at `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gathered {
    /// Seconds since the epoch.
    pub at: i64,
    pub entries: Vec<Entry>,
    pub columns: Vec<ColumnView>,
    pub server: ServerView,
    pub totals: Counts,
    /// A list was cut: there are more files than shown.
    pub truncated: bool,
}

#[derive(Debug)]
struct Cached {
    revision: u64,
    made: Instant,
    gathered: Arc<Gathered>,
}

type Slot = Arc<tokio::sync::Mutex<Option<Cached>>>;

#[derive(Debug, Default)]
pub struct Cache {
    folders: Mutex<BTreeMap<String, Slot>>,
}

impl Cache {
    fn slot(&self, folder_id: &str) -> Slot {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        folders.entry(folder_id.to_string()).or_default().clone()
    }

    /// The fresh answer for the folder at this revision, or a new one from `gather`.
    pub async fn get<E>(
        &self,
        folder_id: &str,
        revision: u64,
        gather: impl Future<Output = Result<Gathered, E>>,
    ) -> Result<Arc<Gathered>, E> {
        let slot = self.slot(folder_id);
        let mut cached = slot.lock().await;
        if let Some(c) = cached.as_ref()
            && c.revision == revision
            && c.made.elapsed() < FRESH
        {
            return Ok(c.gathered.clone());
        }
        let gathered = Arc::new(gather.await?);
        *cached = Some(Cached {
            revision,
            made: Instant::now(),
            gathered: gathered.clone(),
        });
        Ok(gathered)
    }

    /// After an action on the folder's files: the next question asks anew.
    pub fn forget(&self, folder_id: &str) {
        let mut folders = self.folders.lock().unwrap_or_else(PoisonError::into_inner);
        folders.remove(folder_id);
    }
}
