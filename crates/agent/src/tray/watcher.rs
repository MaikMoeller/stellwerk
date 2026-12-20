//! Beim Panel anmelden: der `org.kde.StatusNotifierWatcher` auf dem Session-Bus führt die Items,
//! die der Tray zeigt. Er kann nach dem Agenten kommen (der Dienst startet vor dem Panel), gehen
//! (ein Neustart des Panels) und wiederkommen. Der Agent folgt dafür dem Signal
//! `NameOwnerChanged` des Busses und meldet sich jedes Mal an, wenn einer erscheint: kein Polling,
//! keine Wiederholungen. Spezifikation:
//! <https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/StatusNotifierWatcher/>.

use futures_util::StreamExt;
use zbus::{Connection, fdo::DBusProxy, names::BusName, proxy::CacheProperties};

pub const NAME: &str = "org.kde.StatusNotifierWatcher";

#[zbus::proxy(
    interface = "org.kde.StatusNotifierWatcher",
    default_service = "org.kde.StatusNotifierWatcher",
    default_path = "/StatusNotifierWatcher"
)]
trait Watcher {
    fn register_status_notifier_item(&self, service: &str) -> zbus::Result<()>;
}

async fn register(connection: &Connection, item: &str) {
    let registered = async {
        WatcherProxy::builder(connection)
            // Manche Sandboxen verbieten das Lesen der Properties, und keine wird gebraucht.
            .cache_properties(CacheProperties::No)
            .build()
            .await?
            .register_status_notifier_item(item)
            .await
    };
    match registered.await {
        Ok(()) => tracing::info!("tray icon shown"),
        Err(err) => tracing::warn!("tray icon: the panel refused it: {err}"),
    }
}

/// Meldet `item` (den Namen dieser Verbindung) an, sobald ein Watcher erscheint; endet, wenn
/// der Bus verschwindet.
pub async fn follow(connection: &Connection, item: &str) -> zbus::Result<()> {
    let bus = DBusProxy::new(connection).await?;
    // Erst zuhören, damit ein Watcher, der gerade jetzt erscheint, zwischen beidem nicht verloren
    // geht.
    let mut owners = bus
        .receive_name_owner_changed_with_args(&[(0, NAME)])
        .await?;
    if bus.name_has_owner(BusName::try_from(NAME)?).await? {
        register(connection, item).await;
    } else {
        tracing::info!("no tray yet: no panel with a tray on the session bus, waiting for one");
    }
    while let Some(change) = owners.next().await {
        if change.args()?.new_owner().is_some() {
            register(connection, item).await;
        } else {
            tracing::info!("tray: the panel went away, waiting for it to come back");
        }
    }
    Ok(())
}
