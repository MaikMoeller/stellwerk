import { GAME_PATTERNS } from "./proton";

// Vorlagen für die Ignorier-Muster: fertige Zeilen für das, was kaum jemand übertragen will. Die
// Syntax steht in Syncthings `users/ignoring.rst`: Ein Muster ohne `/` gilt in jeder Tiefe, und
// das erste passende entscheidet.

export type TemplateId = "game" | "system" | "development" | "temporary";

export const TEMPLATE_PATTERNS: Record<TemplateId, readonly string[]> = {
  game: GAME_PATTERNS,
  // `(?d)`: Syncthing löscht sie mit, wenn ein anderes Gerät ihr Verzeichnis löscht.
  // Die Papierkörbe haben das nicht: Darin liegt, was jemand vielleicht zurückholen will.
  // `(?i)`: Windows schreibt diese Namen mal groß, mal klein.
  system: [
    "(?d).DS_Store",
    "(?d)._*",
    "(?d)(?i)Thumbs.db",
    "(?d)(?i)desktop.ini",
    "(?d).directory",
    ".Spotlight-V100",
    ".fseventsd",
    ".Trashes",
    ".Trash-*",
    "(?i)$RECYCLE.BIN",
    "System Volume Information",
  ],
  // Ohne `build` und `dist`: So heißen auch Ordner, die jemand behalten will.
  development: ["node_modules", "target", ".venv", "__pycache__", ".gradle", ".next"],
  temporary: ["~$*", ".~lock.*#", "*.tmp", "*.part", "*.crdownload"],
};

export const TEMPLATE_IDS = Object.keys(TEMPLATE_PATTERNS) as TemplateId[];

/**
 * Die Muster einer Vorlage hinter den vorhandenen, ohne doppelte Zeilen: So gelten eigene
 * Ausnahmen mit `!` weiter.
 */
export const withTemplate = (lines: string[], id: TemplateId): string[] => [
  ...lines,
  ...TEMPLATE_PATTERNS[id].filter((pattern) => !lines.includes(pattern)),
];

export const hasTemplate = (lines: string[], id: TemplateId): boolean =>
  TEMPLATE_PATTERNS[id].every((pattern) => lines.includes(pattern));
