/** `build` once per value: an answer of the server is never changed, only replaced. */
export function once<K extends object, V>(build: (from: K) => V): (from: K) => V {
  const built = new WeakMap<K, V>();
  return (from) => {
    const known = built.get(from);
    if (known !== undefined) return known;
    const value = build(from);
    built.set(from, value);
    return value;
  };
}
