type Fields = Record<string, unknown>;

const isObject = (value: unknown): value is Fields =>
  typeof value === "object" && value !== null && !Array.isArray(value);

/**
 * `target` with a JSON merge patch applied (RFC 7386): `null` removes a field, lists are replaced.
 * The other side of `crates/zentrale/src/api/patch.rs`.
 */
export function merge(target: unknown, patch: unknown): unknown {
  if (!isObject(patch)) return patch;
  const before = isObject(target) ? target : {};
  const kept = Object.entries(before).filter(([key]) => !Object.hasOwn(patch, key));
  const changed = Object.entries(patch)
    .filter(([, value]) => value !== null)
    .map(([key, value]) => [key, merge(before[key], value)]);
  return Object.fromEntries([...kept, ...changed]);
}
