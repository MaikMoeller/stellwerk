/**
 * Die Vorlage „Spiel (Proton)“ für die Ignorier-Muster: Der Prefix bleibt auf jedem Gerät, wie
 * Proton ihn angelegt hat (Einstellungen, Treiber, Shader-Cache passen nur zu diesem Gerät).
 *
 * Auch die Spielstände darin bleiben draußen: Die überträgt Spielstand, und zwei Programme, die
 * dieselbe Datei schreiben, machen Konflikte. Ausnahmen mit `!` würden außerdem die Ordner auf
 * dem Weg dorthin im Index lassen, die ein Gerät mit diesem Muster dann als fehlend meldet.
 */

/** Die Muster für einen Prefix. */
export const protonPatterns = (prefix: string): string[] => [`/${prefix}`];

/** Die Prefixe, die die Muster noch nicht ignorieren. */
export const prefixesToIgnore = (lines: string[], prefixes: string[]): string[] =>
  prefixes.filter((prefix) => !lines.includes(`/${prefix}`));

/** Die Vorlage für `prefixes` vor die vorhandenen Muster gesetzt, ohne doppelte Zeilen. */
export const withProtonTemplate = (lines: string[], prefixes: string[]): string[] => {
  const template = prefixes.flatMap(protonPatterns);
  return [...template, ...lines.filter((line) => !template.includes(line))];
};
