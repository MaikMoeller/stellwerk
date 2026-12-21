/** Auto follows the system; light and dark are fixed. The names are those of @firsttris/design. */
export type Theme = "auto" | "light" | "dark";

export const themes: readonly Theme[] = ["auto", "light", "dark"];

// public/theme-init.js reads it back before the first paint, with the same key.
const key = "stellwerk-theme";

/** Anything unknown, including nothing stored yet, means "follow the system". Before the shared
    design it was called "system"; a choice stored then still means the same. */
export function parseTheme(value: string | null | undefined): Theme {
  return themes.find((theme) => theme === value) ?? "auto";
}

// Storage can throw (blocked site data); the theme is a convenience, so that is not an error.
export function saveTheme(storage: Storage, theme: Theme): void {
  try {
    storage.setItem(key, theme);
  } catch {}
}

/** The tokens of @firsttris/design pick their colours by `data-theme`; "auto" lets the browser
    follow the system, live and without script. */
export function applyTheme(root: HTMLElement, theme: Theme): void {
  root.dataset.theme = theme;
}

// The one source of truth is `data-theme` on <html>: the shell shows the switch twice (in the
// bar below lg, in the sidebar from lg), and both must show the same choice.
const listeners = new Set<() => void>();

/** For useSyncExternalStore: called whenever chooseTheme changes the theme. */
export function subscribeTheme(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function currentTheme(root: HTMLElement = document.documentElement): Theme {
  return parseTheme(root.dataset.theme);
}

/** Keeps the choice in the browser, applies it and tells every switch. */
export function chooseTheme(
  theme: Theme,
  storage: Storage = localStorage,
  root: HTMLElement = document.documentElement,
): void {
  saveTheme(storage, theme);
  applyTheme(root, theme);
  for (const listener of listeners) listener();
}
