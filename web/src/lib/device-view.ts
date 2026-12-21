/** The devices as cards in a grid or as rows in a list. */
export type DeviceView = "cards" | "list";

const key = "stellwerk-device-view";

// Storage can throw (blocked site data); the view is a convenience, so that is not an error.
export function loadDeviceView(storage: Storage): DeviceView {
  try {
    return storage.getItem(key) === "list" ? "list" : "cards";
  } catch {
    return "cards";
  }
}

export function saveDeviceView(storage: Storage, view: DeviceView): void {
  try {
    storage.setItem(key, view);
  } catch {}
}
