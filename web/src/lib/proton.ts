/**
 * Die Vorlage „Spiel (Proton)“ für die Ignorier-Muster: Der Prefix bleibt auf jedem Gerät, wie
 * Proton ihn angelegt hat (Einstellungen, Treiber, Shader-Cache passen nur zu diesem Gerät).
 *
 * Auch die Spielstände darin bleiben draußen: Die überträgt Spielstand, und zwei Programme, die
 * dieselbe Datei schreiben, machen Konflikte. Ausnahmen mit `!` würden außerdem die Ordner auf
 * dem Weg dorthin im Index lassen, die ein Gerät mit diesem Muster dann als fehlend meldet.
 */

/**
 * Die Vorlage, solange der Hub keinen Prefix kennt, etwa für einen neuen Ordner: die üblichen
 * Namen, ohne `/` davor in jeder Tiefe (`Hades/prefix`, `compatdata/<appid>/pfx`).
 */
export const GAME_PATTERNS: readonly string[] = ["prefix", "pfx"];

const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);

/** Die Prefixe, die die Muster noch nicht ignorieren, weder mit ihrem Pfad noch mit ihrem Namen. */
export const prefixesToIgnore = (lines: string[], prefixes: string[]): string[] =>
  prefixes.filter((prefix) => !lines.includes(`/${prefix}`) && !lines.includes(baseName(prefix)));

/** Ob ein Muster einen Prefix mit üblichem Namen ignoriert, irgendwo oder an einer Stelle. */
const ignoresPrefix = (line: string) =>
  GAME_PATTERNS.includes(line) || (line.startsWith("/") && GAME_PATTERNS.includes(baseName(line)));

/** Was der Vorlage in den Mustern fehlt: die gefundenen Prefixe, ohne Fund die üblichen Namen. */
export const missingPatterns = (lines: string[], prefixes: string[]): string[] => {
  if (prefixes.length > 0) return prefixesToIgnore(lines, prefixes).map((prefix) => `/${prefix}`);
  return lines.some(ignoresPrefix) ? [] : [...GAME_PATTERNS];
};

/** Die Muster der Vorlage vor die vorhandenen gesetzt, ohne doppelte Zeilen. */
export const withPatterns = (lines: string[], template: string[]): string[] => [
  ...template,
  ...lines.filter((line) => !template.includes(line)),
];
