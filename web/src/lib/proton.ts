/**
 * Die Vorlage „Spiel (Proton)“ für die Ignorier-Muster: Der Prefix bleibt auf jedem Gerät, wie
 * Proton ihn angelegt hat (Einstellungen, Treiber, Shader-Cache passen nur zu diesem Gerät), die
 * Spielstände darin werden synchronisiert.
 *
 * Syncthing nimmt das erste passende Muster; die Ausnahmen mit `!` stehen deshalb vor dem
 * Prefix. Weil sie tiefer liegen, durchsucht Syncthing den ignorierten Prefix trotzdem
 * (`lib/ignore/ignore.go`, `allowsSkippingIgnoredDirs`).
 */

/** Wo Spiele unter Proton ihre Stände ablegen, relativ zum Benutzerordner in `drive_c`. */
const SAVE_DIRS = [
  // Unreal Engine: AppData/Local/<Spiel>/Saved/SaveGames, die Einstellungen daneben in Saved/Config.
  "AppData/Local/*/Saved/SaveGames",
  // Der Windows-Ordner „Gespeicherte Spiele“.
  "Saved Games",
];

/** Die Muster für einen Prefix, die Ausnahmen zuerst. */
export const protonPatterns = (prefix: string): string[] => [
  ...SAVE_DIRS.map((dir) => `!/${prefix}/drive_c/users/*/${dir}`),
  `/${prefix}`,
];

/** Die Prefixe, die die Muster noch nicht ignorieren. */
export const prefixesToIgnore = (lines: string[], prefixes: string[]): string[] =>
  prefixes.filter((prefix) => !lines.includes(`/${prefix}`));

/** Die Vorlage für `prefixes` vor die vorhandenen Muster gesetzt, ohne doppelte Zeilen. */
export const withProtonTemplate = (lines: string[], prefixes: string[]): string[] => {
  const template = prefixes.flatMap(protonPatterns);
  return [...template, ...lines.filter((line) => !template.includes(line))];
};
