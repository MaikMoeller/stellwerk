//! Die Ausschlussmuster eines Ordners in Syncthing.

use reqwest::Method;
use serde::Deserialize;

use super::Client;
use crate::error::{Error, Result, repeatable, without_included_lines};

/// `ignore` steht auch neben einem `error` (lib/model/model.go, `LoadIgnores`); der kommt mit 200
/// (lib/api/api.go, `getDBIgnores`).
#[derive(Deserialize)]
pub(super) struct Ignores {
    ignore: Option<Vec<String>>,
    error: Option<String>,
}

impl Ignores {
    /// Die Zeilen, wie der Abgleich sie sieht. Mit einem Fehler gelten sie nicht: Er steht als
    /// Kommentar davor, damit sie von jedem Soll abweichen und der nächste Versuch sie wieder
    /// setzt, statt sie für angewendet zu halten.
    pub(super) fn in_effect(self) -> Vec<String> {
        let error = self.error.map(|error| format!("# not in effect: {error}"));
        error
            .into_iter()
            .chain(self.ignore.unwrap_or_default())
            .collect()
    }
}

impl Client {
    /// `GET /rest/db/ignores?folder={id}`: the lines of `.stignore`, empty without one.
    pub async fn ignores(&self, folder: &str) -> Result<Vec<String>> {
        let ignores = self.read_ignores(folder).await?;
        Ok(ignores.ignore.unwrap_or_default())
    }

    pub(super) async fn read_ignores(&self, folder: &str) -> Result<Ignores> {
        let mut url = self.url(&["rest", "db", "ignores"]);
        url.query_pairs_mut().append_pair("folder", folder);
        Ok(self.send_to(Method::GET, url, |r| r).await?.json().await?)
    }

    /// `POST /rest/db/ignores?folder={id}`: replaces the folder's `.stignore`. Syncthing schreibt
    /// auch Muster, die es nicht lesen kann, und hält den Ordner damit an; das ist hier ein Fehler.
    /// Ohne Muster und ohne Datei fragt es erst gar nicht: Auf einem nur lesbaren Datenträger scheitert
    /// auch das Entfernen einer Datei, die es nicht gibt.
    pub async fn set_ignores(&self, folder: &str, lines: &[String]) -> Result<()> {
        if lines.is_empty() && self.read_ignores(folder).await?.in_effect().is_empty() {
            return Ok(());
        }
        let mut url = self.url(&["rest", "db", "ignores"]);
        url.query_pairs_mut().append_pair("folder", folder);
        let body = serde_json::json!({ "ignore": lines });
        let response = self.send_to(Method::POST, url, |r| r.json(&body)).await?;
        match response.json::<Ignores>().await?.error {
            Some(error) => Err(Error::Ignores(repeatable(&without_included_lines(&error)))),
            None => Ok(()),
        }
    }
}
