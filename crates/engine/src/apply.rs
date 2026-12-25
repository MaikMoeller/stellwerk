//! Runs the reconciler's calls against a Syncthing: the side-effect half of reconciling.

use std::path::PathBuf;

use stellwerk_protocol::DesiredState;

use crate::client::Client;
use crate::error::{Error, Result};
use crate::reconcile::{ApiCall, plan};

mod keep_ignores;

/// A call Syncthing refused, and why.
#[derive(Debug)]
pub struct Failure {
    pub call: ApiCall,
    pub error: Error,
}

/// Muster, die schon in einem neuen Ordner lagen, und wo sie jetzt liegen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptIgnores {
    pub folder: String,
    pub path: PathBuf,
}

/// What one reconcile did.
#[derive(Debug, Default)]
pub struct Outcome {
    pub calls: Vec<ApiCall>,
    pub failures: Vec<Failure>,
    pub kept_ignores: Vec<KeptIgnores>,
}

/// Runs every call in order; one that fails does not stop the others (a folder with a bad
/// path must not keep the other folders from being set up). Nur für einen Ordner, der erst starten
/// soll, bleiben die übrigen aus, bis zum nächsten Versuch: Ohne seine Ausschlüsse darf er nicht
/// laufen, und die alten in seinem Verzeichnis sind erst aufzuheben.
pub async fn apply(client: &Client, calls: Vec<ApiCall>) -> Outcome {
    let mut failures = Vec::new();
    let mut kept_ignores = Vec::new();
    for call in &calls {
        if call
            .folder()
            .is_some_and(|folder| starts(&calls, folder) && failed(&failures, folder))
        {
            continue;
        }
        tracing::debug!(?call, "applying");
        let result = match call {
            ApiCall::PutDevice(device) => client.put_device(device).await,
            ApiCall::PutFolder(folder) | ApiCall::StartFolder(folder) => {
                client.put_folder(folder).await
            }
            ApiCall::DeleteFolder(id) => client.delete_folder(id).await,
            ApiCall::DeleteDevice(id) => client.delete_device(id).await,
            ApiCall::KeepIgnores {
                folder,
                path,
                lines,
            } => {
                let kept = keep_ignores::keep(client, folder, path, lines).await;
                kept.map(|path| kept_ignores.extend(path.map(|path| noted(folder, path))))
            }
            ApiCall::SetIgnores { folder, lines } => client.set_ignores(folder, lines).await,
        };
        if let Err(error) = result {
            tracing::warn!(?call, %error, "Syncthing refused a change");
            failures.push(Failure {
                call: call.clone(),
                error,
            });
        }
    }
    Outcome {
        calls,
        failures,
        kept_ignores,
    }
}

fn noted(folder: &str, path: PathBuf) -> KeptIgnores {
    tracing::warn!(
        folder,
        kept = %path.display(),
        "the folder had ignore patterns of its own; they are replaced"
    );
    KeptIgnores {
        folder: folder.to_string(),
        path,
    }
}

fn starts(calls: &[ApiCall], folder: &str) -> bool {
    calls
        .iter()
        .any(|call| matches!(call, ApiCall::StartFolder(start) if start.id == folder))
}

fn failed(failures: &[Failure], folder: &str) -> bool {
    failures
        .iter()
        .any(|failure| failure.call.folder() == Some(folder))
}

/// Reads the actual configuration, plans and applies. Errors are only reading and planning;
/// refused calls are in [`Outcome::failures`].
pub async fn reconcile(client: &Client, desired: &DesiredState) -> Result<Outcome> {
    let calls = plan(&client.actual().await?, desired)?;
    Ok(apply(client, calls).await)
}
