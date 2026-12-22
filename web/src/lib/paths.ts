/** The last part of a path on any system: `C:\Users\demo\Fotos` and `~/Fotos/` give `Fotos`. */
export function baseName(path: string): string {
  return path.split(/[/\\]/).filter(Boolean).at(-1) ?? "";
}

/** Namen von Geräten unter Windows, auch mit Endung. */
const RESERVED = /^(con|prn|aux|nul|(com|lpt)[1-9¹²³])\p{White_Space}*(\.|$)/iu;

/** Der Pfad, den der Server ohne Angabe nimmt; wie `default_path` in store/folders.rs. */
export function defaultPath(label: string): string {
  const name = label
    // Wie `trim` in Rust; das von JavaScript hält andere Zeichen für Leerraum.
    .replace(/^\p{White_Space}+|\p{White_Space}+$/gu, "")
    .replace(/[/\\:*?"<>|\p{Cc}]/gu, "-")
    .replace(/[.\p{White_Space}]+$/u, "");
  if (name === "") return "~/Stellwerk/folder";
  return `~/Stellwerk/${RESERVED.test(name) ? "_" : ""}${name}`;
}
