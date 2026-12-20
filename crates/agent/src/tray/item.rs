//! Das Icon selbst, als `org.kde.StatusNotifierItem` unter `/StatusNotifierItem`: das Panel liest
//! diese Properties und liest sie erneut, wenn ein `New…`-Signal eine Änderung meldet. Spezifikation:
//! <https://www.freedesktop.org/wiki/Specifications/StatusNotifierItem/StatusNotifierItem/>.
//!
//! Eine Methode `Activate` fehlt mit Absicht: das Item ist ein Menü (`ItemIsMenu`). Gibt es
//! `Activate`, wartet GNOMEs AppIndicator-Erweiterung bei jedem Klick einen Doppelklick ab, und
//! Plasma vor 6.4 ruft sie auf und öffnet das Menü nur, wenn sie unbekannt ist (so macht es ksni,
//! `src/dbus_interface.rs`, `MenuOnlyStatusNotifierItem`).

use zbus::{OwnedObjectPath, object_server::SignalEmitter};

use super::{Shared, icon, menu, view::View};

pub const PATH: &str = "/StatusNotifierItem";

/// Der Tooltip als `(sa(iiay)ss)`: Name eines Icons, Pixmaps, Titel, Beschreibung.
type ToolTip = (String, Vec<icon::Pixmap>, String, String);

/// Plasma liest die Beschreibung als Rich Text: Namen werden maskiert, Zeilen werden Umbrüche.
pub fn markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\n', "<br/>")
}

pub fn status(view: &View) -> &'static str {
    if view.attention {
        "NeedsAttention"
    } else {
        "Active"
    }
}

pub struct Item {
    pub shown: Shared,
}

impl Item {
    fn view<T>(&self, read: impl FnOnce(&View) -> T) -> T {
        read(&super::read(&self.shown).view)
    }
}

#[zbus::interface(name = "org.kde.StatusNotifierItem")]
impl Item {
    #[zbus(property)]
    fn category(&self) -> &str {
        "ApplicationStatus"
    }

    #[zbus(property)]
    fn id(&self) -> &str {
        "stellwerk-agent"
    }

    #[zbus(property)]
    fn title(&self) -> String {
        self.view(|v| v.title.clone())
    }

    #[zbus(property)]
    fn status(&self) -> &str {
        self.view(status)
    }

    #[zbus(property)]
    fn window_id(&self) -> i32 {
        0
    }

    #[zbus(property)]
    fn icon_theme_path(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn menu(&self) -> OwnedObjectPath {
        OwnedObjectPath::try_from(menu::PATH).expect("a valid object path")
    }

    #[zbus(property)]
    fn item_is_menu(&self) -> bool {
        true
    }

    /// Leer: die Pixmaps sind das Icon, ein Icon aus dem Theme gibt es nicht.
    #[zbus(property)]
    fn icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn icon_pixmap(&self) -> Vec<icon::Pixmap> {
        self.view(|v| icon::pixmaps(v.look))
    }

    #[zbus(property)]
    fn overlay_icon_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn overlay_icon_pixmap(&self) -> Vec<icon::Pixmap> {
        vec![]
    }

    #[zbus(property)]
    fn attention_icon_name(&self) -> &str {
        ""
    }

    /// Dasselbe Bild: es sagt schon, was Aufmerksamkeit braucht.
    #[zbus(property)]
    fn attention_icon_pixmap(&self) -> Vec<icon::Pixmap> {
        self.view(|v| icon::pixmaps(v.look))
    }

    #[zbus(property)]
    fn attention_movie_name(&self) -> &str {
        ""
    }

    #[zbus(property)]
    fn tool_tip(&self) -> ToolTip {
        self.view(|v| {
            (
                String::new(),
                vec![],
                v.title.clone(),
                markup(&v.description),
            )
        })
    }

    /// Das Panel zeichnet das Menü selbst.
    fn context_menu(&self, _x: i32, _y: i32) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::UnknownMethod(
            "the menu is at Menu".into(),
        ))
    }

    fn secondary_activate(&self, _x: i32, _y: i32) {}

    fn scroll(&self, _delta: i32, _orientation: &str) {}

    #[zbus(signal)]
    pub async fn new_title(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_attention_icon(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_tool_tip(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;

    #[zbus(signal)]
    pub async fn new_status(emitter: &SignalEmitter<'_>, status: &str) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_inject_markup_and_lines_become_breaks() {
        assert_eq!(
            markup("Fotos & Videos <alt>\nOffline"),
            "Fotos &amp; Videos &lt;alt&gt;<br/>Offline"
        );
    }
}
