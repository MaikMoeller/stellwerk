//! A small client for Syncthing's REST API (<https://docs.syncthing.net/dev/rest.html>).

use std::collections::BTreeMap;
use std::time::Duration;

use reqwest::{Method, RequestBuilder, Url};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::monitor::{CompletionReply, Event, FolderSummary};
use crate::out_of_sync::{FileErrors, FileInfo, FileReply, LocalChanged, Need};
use crate::syncthing_config::{Actual, Config, DeviceConfig, FolderConfig};

/// How long a call may take: a stalled Syncthing must not block the monitor or a reconcile
/// forever. Generous: some answers come from the database of a large folder.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// `POST /rest/db/scan` answers only once the scan is done (lib/api/api.go, `postDBScan`).
const SCAN_TIMEOUT: Duration = Duration::from_secs(60 * 60);

/// Where a Syncthing listens and the key that opens it.
#[derive(Clone)]
pub struct Client {
    http: reqwest::Client,
    base: Url,
    api_key: String,
}

/// Without the API key, so that no log shows it.
impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base", &self.base.as_str())
            .finish_non_exhaustive()
    }
}

/// One archived version of a file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileVersion {
    /// When it was archived, RFC 3339; passed back as is to restore it.
    pub version_time: String,
    pub mod_time: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct Ignores {
    ignore: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct SystemStatus {
    #[serde(rename = "myID")]
    my_id: String,
}

impl Client {
    /// `base` is the GUI address, e.g. `http://127.0.0.1:41384`.
    pub fn new(base: Url, api_key: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .build()
            .expect("an HTTP client with a timeout builds like the default one");
        Self {
            http,
            base,
            api_key: api_key.into(),
        }
    }

    /// `GET /rest/system/ping`
    pub async fn ping(&self) -> Result<()> {
        self.send(Method::GET, &["rest", "system", "ping"], |r| r)
            .await
            .map(drop)
    }

    /// The device ID from `GET /rest/system/status`.
    pub async fn my_id(&self) -> Result<String> {
        let status: SystemStatus = self.get_json(&["rest", "system", "status"]).await?;
        Ok(status.my_id)
    }

    /// The managed part of `GET /rest/config`.
    pub async fn config(&self) -> Result<Config> {
        self.get_json(&["rest", "config"]).await
    }

    /// The whole of `GET /rest/config`, untyped.
    pub async fn config_raw(&self) -> Result<serde_json::Value> {
        self.get_json(&["rest", "config"]).await
    }

    /// Own device ID and configuration, the input of [`crate::plan`].
    pub async fn actual(&self) -> Result<Actual> {
        let config = self.config().await?;
        let mut ignores = BTreeMap::new();
        for folder in &config.folders {
            ignores.insert(folder.id.clone(), self.ignores(&folder.id).await?);
        }
        Ok(Actual {
            my_id: self.my_id().await?,
            config,
            ignores,
        })
    }

    /// `GET /rest/db/ignores?folder={id}`: the lines of `.stignore`, empty without one.
    pub async fn ignores(&self, folder: &str) -> Result<Vec<String>> {
        let mut url = self.url(&["rest", "db", "ignores"]);
        url.query_pairs_mut().append_pair("folder", folder);
        let response = self.send_to(Method::GET, url, |r| r).await?;
        let ignores: Ignores = response.json().await?;
        Ok(ignores.ignore.unwrap_or_default())
    }

    /// `POST /rest/db/ignores?folder={id}`: replaces the folder's `.stignore`.
    pub async fn set_ignores(&self, folder: &str, lines: &[String]) -> Result<()> {
        let mut url = self.url(&["rest", "db", "ignores"]);
        url.query_pairs_mut().append_pair("folder", folder);
        let body = serde_json::json!({ "ignore": lines });
        self.send_to(Method::POST, url, |r| r.json(&body))
            .await
            .map(drop)
    }

    /// `PUT /rest/config/devices/{id}`
    pub async fn put_device(&self, device: &DeviceConfig) -> Result<()> {
        let path = ["rest", "config", "devices", &device.device_id];
        self.send(Method::PUT, &path, |r| r.json(device))
            .await
            .map(drop)
    }

    /// `DELETE /rest/config/devices/{id}`
    pub async fn delete_device(&self, id: &str) -> Result<()> {
        let path = ["rest", "config", "devices", id];
        self.send(Method::DELETE, &path, |r| r).await.map(drop)
    }

    /// `PUT /rest/config/folders/{id}`
    pub async fn put_folder(&self, folder: &FolderConfig) -> Result<()> {
        let path = ["rest", "config", "folders", &folder.id];
        self.send(Method::PUT, &path, |r| r.json(folder))
            .await
            .map(drop)
    }

    /// `DELETE /rest/config/folders/{id}`
    pub async fn delete_folder(&self, id: &str) -> Result<()> {
        let path = ["rest", "config", "folders", id];
        self.send(Method::DELETE, &path, |r| r).await.map(drop)
    }

    /// `POST /rest/db/scan?folder={id}`: rescan a folder now instead of waiting for the watcher.
    pub async fn scan(&self, folder: &str) -> Result<()> {
        self.scan_paths(folder, &[]).await
    }

    /// The same for `paths` in the folder alone (`&sub={path}…`), files or directories, also ones
    /// that are gone; the whole folder when empty (lib/model/folder.go, `scanSubdirs`).
    pub async fn scan_paths(&self, folder: &str, paths: &[String]) -> Result<()> {
        let mut url = self.url(&["rest", "db", "scan"]);
        url.query_pairs_mut()
            .append_pair("folder", folder)
            .extend_pairs(paths.iter().map(|path| ("sub", path)));
        let scan = self.send_to(Method::POST, url, |r| r.timeout(SCAN_TIMEOUT));
        scan.await.map(drop)
    }

    /// `GET /rest/db/status?folder={id}`
    pub async fn folder_summary(&self, folder: &str) -> Result<FolderSummary> {
        let mut url = self.url(&["rest", "db", "status"]);
        url.query_pairs_mut().append_pair("folder", folder);
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `GET /rest/db/completion?folder={id}&device={id}`: how much of the folder the other
    /// device has, from its index, also while it is offline.
    pub async fn completion(&self, folder: &str, device: &str) -> Result<CompletionReply> {
        let mut url = self.url(&["rest", "db", "completion"]);
        url.query_pairs_mut()
            .append_pair("folder", folder)
            .append_pair("device", device);
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `GET /rest/db/need?folder={id}&perpage={n}`: what this device still lacks, the
    /// transfers running and queued first (lib/api/api.go, `getDBNeed`).
    pub async fn need(&self, folder: &str, per_page: u32) -> Result<Need> {
        self.paged(&["rest", "db", "need"], &[("folder", folder)], per_page)
            .await
    }

    /// `GET /rest/db/localchanged?folder={id}&perpage={n}`: the items changed here in a folder
    /// that only receives (lib/model/model.go, `LocalChangedFolderFiles`).
    pub async fn local_changed(&self, folder: &str, per_page: u32) -> Result<Vec<FileInfo>> {
        self.local_changed_page(folder, 1, per_page).await
    }

    /// One page of [`Self::local_changed`], counted from 1.
    pub async fn local_changed_page(
        &self,
        folder: &str,
        page: u32,
        per_page: u32,
    ) -> Result<Vec<FileInfo>> {
        let path = ["rest", "db", "localchanged"];
        let reply: LocalChanged = self
            .page(&path, &[("folder", folder)], page, per_page)
            .await?;
        Ok(reply.files)
    }

    /// `GET /rest/db/remoteneed?folder={id}&device={id}&perpage={n}`: what another device
    /// lacks, from its index (lib/model/model.go, `RemoteNeedFolderFiles`).
    pub async fn remote_need(
        &self,
        folder: &str,
        device: &str,
        per_page: u32,
    ) -> Result<Vec<FileInfo>> {
        let query = [("folder", folder), ("device", device)];
        let reply: LocalChanged = self
            .paged(&["rest", "db", "remoteneed"], &query, per_page)
            .await?;
        Ok(reply.files)
    }

    /// `GET /rest/folder/errors?folder={id}&perpage={n}`: files that failed to sync.
    pub async fn folder_errors(&self, folder: &str, per_page: u32) -> Result<FileErrors> {
        self.paged(
            &["rest", "folder", "errors"],
            &[("folder", folder)],
            per_page,
        )
        .await
    }

    /// `GET /rest/db/file?folder={id}&file={path}`: the local and the global version of one
    /// file (lib/api/api.go, `getDBFile`).
    pub async fn file(&self, folder: &str, path: &str) -> Result<FileReply> {
        let mut url = self.url(&["rest", "db", "file"]);
        url.query_pairs_mut()
            .append_pair("folder", folder)
            .append_pair("file", path);
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `POST /rest/db/revert?folder={id}`: gives up the local changes of a folder that only
    /// receives. Syncthing starts it and answers at once (lib/api/api.go, `postDBRevert`).
    pub async fn revert(&self, folder: &str) -> Result<()> {
        let mut url = self.url(&["rest", "db", "revert"]);
        url.query_pairs_mut().append_pair("folder", folder);
        self.send_to(Method::POST, url, |r| r).await.map(drop)
    }

    /// The first page of a paged list (lib/api/api.go, `getPagingParams`).
    async fn paged<T: DeserializeOwned>(
        &self,
        path: &[&str],
        query: &[(&str, &str)],
        per_page: u32,
    ) -> Result<T> {
        self.page(path, query, 1, per_page).await
    }

    /// One page of a paged list, counted from 1.
    async fn page<T: DeserializeOwned>(
        &self,
        path: &[&str],
        query: &[(&str, &str)],
        page: u32,
        per_page: u32,
    ) -> Result<T> {
        let mut url = self.url(path);
        url.query_pairs_mut()
            .extend_pairs(query)
            .append_pair("page", &page.to_string())
            .append_pair("perpage", &per_page.to_string());
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `GET /rest/events?since=…&events=…&timeout=…`: waits `timeout_secs` at most.
    pub async fn events(&self, since: u64, kinds: &str, timeout_secs: u32) -> Result<Vec<Event>> {
        let mut url = self.url(&["rest", "events"]);
        url.query_pairs_mut()
            .append_pair("since", &since.to_string())
            .append_pair("events", kinds)
            .append_pair("timeout", &timeout_secs.to_string());
        let wait = Duration::from_secs(timeout_secs.into()) + REQUEST_TIMEOUT;
        Ok(self
            .send_to(Method::GET, url, |r| r.timeout(wait))
            .await?
            .json()
            .await?)
    }

    /// `GET /rest/folder/versions?folder={id}`: archived versions by file path
    /// (lib/versioner/versioner.go, `FileVersion`).
    pub async fn versions(&self, folder: &str) -> Result<BTreeMap<String, Vec<FileVersion>>> {
        let mut url = self.url(&["rest", "folder", "versions"]);
        url.query_pairs_mut().append_pair("folder", folder);
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `POST /rest/folder/versions?folder={id}`: puts versions back, path → `version_time` as
    /// the listing gave it; Syncthing archives each current file first. Returns errors by path.
    pub async fn restore_versions(
        &self,
        folder: &str,
        versions: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        let mut url = self.url(&["rest", "folder", "versions"]);
        url.query_pairs_mut().append_pair("folder", folder);
        Ok(self
            .send_to(Method::POST, url, |r| r.json(versions))
            .await?
            .json()
            .await?)
    }

    /// `POST /rest/system/shutdown`
    pub async fn shutdown(&self) -> Result<()> {
        self.send(Method::POST, &["rest", "system", "shutdown"], |r| r)
            .await
            .map(drop)
    }

    pub(crate) async fn get_json<T: DeserializeOwned>(&self, path: &[&str]) -> Result<T> {
        let response = self.send(Method::GET, path, |r| r).await?;
        Ok(response.json().await?)
    }

    async fn send(
        &self,
        method: Method,
        path: &[&str],
        build: impl FnOnce(RequestBuilder) -> RequestBuilder,
    ) -> Result<reqwest::Response> {
        self.send_to(method, self.url(path), build).await
    }

    pub(crate) async fn send_to(
        &self,
        method: Method,
        url: Url,
        build: impl FnOnce(RequestBuilder) -> RequestBuilder,
    ) -> Result<reqwest::Response> {
        let request = self
            .http
            .request(method.clone(), url.clone())
            .header("X-API-Key", &self.api_key);
        let response = build(request).send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        Err(Error::Api {
            method,
            path: url.path().to_string(),
            status,
            body: response.text().await.unwrap_or_default(),
        })
    }

    /// Joins the segments onto the base, percent-encoding each (folder IDs are free text).
    pub(crate) fn url(&self, segments: &[&str]) -> Url {
        let mut url = self.base.clone();
        url.path_segments_mut()
            .expect("an http base URL has path segments")
            .pop_if_empty()
            .extend(segments);
        url
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_ids_are_one_encoded_path_segment() {
        let client = Client::new("http://127.0.0.1:41384".parse().unwrap(), "key");
        let url = client.url(&["rest", "config", "folders", "a b/c"]);
        assert_eq!(
            url.as_str(),
            "http://127.0.0.1:41384/rest/config/folders/a%20b%2Fc"
        );
    }

    #[test]
    fn debug_output_leaves_the_key_out() {
        let client = Client::new("http://127.0.0.1:41384".parse().unwrap(), "s3cr3t");
        let shown = format!("{client:?}");
        assert!(shown.contains("127.0.0.1:41384") && !shown.contains("s3cr3t"));
    }
}
