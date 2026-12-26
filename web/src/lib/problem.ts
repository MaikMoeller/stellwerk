import { m } from "../paraglide/messages.js";

// Errors come from Syncthing and the operating system, in English and for experts. For the usual
// ones, a sentence says what to do about them.

const HINTS: readonly [RegExp, () => string][] = [
  [
    /no space left|not enough space|insufficient space|disk (is )?full|quota exceeded/i,
    m.problem_full,
  ],
  [/permission denied|access is denied|operation not permitted|not writable/i, m.problem_denied],
  [/folder path missing|folder marker missing/i, m.problem_missing],
  [/read-only file system/i, m.problem_read_only],
  [/file name too long/i, m.problem_name_long],
  [/used by another process|sharing violation|resource busy|text file busy/i, m.problem_in_use],
];

/** The error, and behind it what helps, where that is known. */
export function withHint(message: string): string {
  const hint = HINTS.find(([pattern]) => pattern.test(message))?.[1]();
  return hint ? `${message.replace(/[.\s]+$/, "")}. ${hint}` : message;
}
