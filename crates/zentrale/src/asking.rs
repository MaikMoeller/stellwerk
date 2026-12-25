//! What the Zentrale asks a connected device's agent for, each with its own patience
//! ([`browse`]).

use std::time::Duration;

use stellwerk_protocol::messages::{Directory, Matches};
use stellwerk_protocol::out_of_sync::{FolderFiles, Reverted};

use crate::app::App;
use crate::browse::{self, BrowseError, Request};

type Result<T, E = BrowseError> = std::result::Result<T, E>;

impl App {
    /// A directory on a connected device, for the folder picker.
    pub async fn browse(&self, device_id: &str, path: String) -> Result<Directory> {
        let request = Request::Browse { path };
        browse::listing(self.ask(device_id, request, browse::ANSWER_TIMEOUT).await?)
    }

    /// Directories on a connected device whose name matches `query`, below `path` (its home
    /// directory when empty).
    pub async fn search(&self, device_id: &str, path: String, query: String) -> Result<Matches> {
        let request = Request::Search { path, query };
        browse::matches(self.ask(device_id, request, browse::SEARCH_TIMEOUT).await?)
    }

    /// Asks a connected agent to replace itself with this Zentrale's version.
    pub async fn update_agent(&self, device_id: &str) -> Result<()> {
        let version = env!("CARGO_PKG_VERSION").to_string();
        let request = Request::Update { version };
        browse::updated(self.ask(device_id, request, browse::UPDATE_TIMEOUT).await?)
    }

    /// Why a folder (its engine ID) is not complete on a connected device; `paths` are what the
    /// hub counts as missing there.
    pub async fn out_of_sync(
        &self,
        device_id: &str,
        folder: String,
        paths: Vec<String>,
        limit: u32,
    ) -> Result<FolderFiles> {
        let request = Request::OutOfSync {
            folder,
            paths,
            limit,
        };
        browse::out_of_sync(
            self.ask(device_id, request, browse::OUT_OF_SYNC_TIMEOUT)
                .await?,
        )
    }

    /// Gives up the local changes in a folder (its engine ID) that a device only receives.
    pub async fn revert(&self, device_id: &str, folder: String) -> Result<Reverted> {
        let request = Request::Revert { folder };
        browse::reverted(self.ask(device_id, request, browse::REVERT_TIMEOUT).await?)
    }

    async fn ask(
        &self,
        device_id: &str,
        request: Request,
        timeout: Duration,
    ) -> Result<browse::Answer> {
        browse::ask(self.jobs(device_id), request, timeout).await
    }
}
