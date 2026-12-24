// Whether "Needs you" on the overview is unfolded; remembered per browser. Until someone
// chose, it is open when something is urgent (`urgent` in needs.ts).

const key = "stellwerk-needs-open";

/** What was chosen last, `undefined` if nothing was. */
export function loadNeedsOpen(storage: Storage): boolean | undefined {
  try {
    const chosen = storage.getItem(key);
    return chosen === null ? undefined : chosen === "true";
  } catch {
    return undefined;
  }
}

export function saveNeedsOpen(storage: Storage, open: boolean): void {
  try {
    storage.setItem(key, String(open));
  } catch {}
}
