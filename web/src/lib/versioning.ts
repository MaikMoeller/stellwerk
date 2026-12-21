import type { Versioning } from "../api/types";

/** Die Auswahl in den Einstellungen eines Ordners, in Tagen; 0 heißt aus. */
export const KEEP_DAYS = [0, 30, 90, 365, 1095];

/** Wie viele Tage der Hub Versionen hält; 0, wenn er keine hält. */
export const keepDays = (versioning: Versioning): number =>
  versioning.type === "staggered" ? versioning.max_age_days : 0;

export const versioningFor = (days: number): Versioning =>
  days === 0 ? { type: "none" } : { type: "staggered", max_age_days: days };

/** Die Auswahl, dazu der aktuelle Wert, wenn er nicht darin steht (etwa per API gesetzt). */
export const keepChoices = (current: number): number[] =>
  KEEP_DAYS.includes(current) ? KEEP_DAYS : [...KEEP_DAYS, current].sort((a, b) => a - b);

/** Wovor vor dem Speichern gewarnt wird: Aus lässt Neues ohne Version, kürzer löscht Altes. */
export type KeepWarning = "off" | "shorter" | null;

export function keepWarning(from: number, to: number): KeepWarning {
  if (to === from || from === 0) return null;
  if (to === 0) return "off";
  return to < from ? "shorter" : null;
}
