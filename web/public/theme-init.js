// Sets the stored theme before the first paint, so a fixed light or dark theme does not flash
// the system's while the app loads. A classic script in <head>, not inline: the Zentrale's CSP
// allows scripts only from its own files. Same key and values as src/lib/theme.ts; anything else
// (nothing stored, "auto", the old "system") leaves index.html's data-theme="auto".
try {
  const stored = localStorage.getItem("stellwerk-theme");
  if (stored === "light" || stored === "dark") document.documentElement.dataset.theme = stored;
} catch (_) {
  // Blocked site data: follow the system.
}
