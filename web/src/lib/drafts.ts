// What a draft keeps, by key. `sending` holds the entries under way to the server: the stored
// value they are compared with is about to change, so going back to it is an edit, too.

type Entries<T> = Readonly<Record<string, T>>;

/** Only what differs from the stored state or replaces something under way. */
export function onlyEdits<T>(
  entries: Entries<T>,
  stored: (key: string) => T,
  sending: Entries<T> = {},
): Record<string, T> {
  return Object.fromEntries(
    Object.entries(entries).filter(([key, value]) => key in sending || value !== stored(key)),
  );
}

/** Once `sent` is saved: only what was changed since stays. */
export function withoutSent<T>(entries: Entries<T>, sent: Entries<T>): Record<string, T> {
  return Object.fromEntries(
    Object.entries(entries).filter(([key, value]) => !(key in sent && sent[key] === value)),
  );
}
