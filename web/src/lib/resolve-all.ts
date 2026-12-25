import type { Conflict, Keep } from "../api/types";

/** What to do with every conflict of a folder at once. */
export const RULES: readonly Keep[] = ["newer", "both", "original", "copy"];

/**
 * The conflicts a decision resolves, oldest first. Without a current version there is none to
 * keep, so „original“ leaves those open. Which version is newer the server decides when it
 * resolves: its list can be minutes old.
 */
export const toResolve = (conflicts: readonly Conflict[], keep: Keep): readonly string[] =>
  conflicts
    .filter((c) => keep !== "original" || c.originalSize !== null)
    .sort((a, b) => a.at - b.at)
    .map(({ path }) => path);
