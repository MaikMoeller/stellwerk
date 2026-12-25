/** The patterns in a text, as the server keeps them: without empty lines and trailing blanks. */
export const linesOf = (text: string): string[] =>
  text
    .split("\n")
    .map((line) => line.trimEnd())
    .filter(Boolean);

export const sameLines = (a: readonly string[], b: readonly string[]): boolean =>
  a.join("\n") === b.join("\n");

/** What someone else added and removed since `base`. */
export const lineChanges = (base: readonly string[], now: readonly string[]) => ({
  added: now.filter((line) => !base.includes(line)),
  removed: base.filter((line) => !now.includes(line)),
});
