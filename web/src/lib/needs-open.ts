// Whether "Needs you" on the overview is unfolded; remembered per browser. Folded at first: the
// heading with the count says enough, and the matrix starts further up.

const key = "stellwerk-needs-open";

export function loadNeedsOpen(storage: Storage): boolean {
  try {
    return storage.getItem(key) === "true";
  } catch {
    return false;
  }
}

export function saveNeedsOpen(storage: Storage, open: boolean): void {
  try {
    storage.setItem(key, String(open));
  } catch {}
}
