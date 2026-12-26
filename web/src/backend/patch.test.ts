import { expect, it } from "vitest";
import { merge } from "./patch";

// The same cases as in crates/zentrale/src/api/patch.rs, which goes the other way.
it.each([
  [{ a: 1 }, {}, { a: 1 }],
  [{ a: { x: 1, y: 2 }, b: 3 }, { a: { y: 4 } }, { a: { x: 1, y: 4 }, b: 3 }],
  [{ a: { x: 1 }, b: {} }, { a: null, b: { z: { n: 1 } } }, { b: { z: { n: 1 } } }],
  [{ l: [1, { k: 2 }] }, { l: [{ k: null }] }, { l: [{ k: null }] }],
])("applies a patch to %j", (before, patch, after) => {
  expect(merge(before, patch)).toEqual(after);
});
