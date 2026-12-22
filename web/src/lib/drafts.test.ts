import { expect, it } from "vitest";
import { onlyEdits, withoutSent } from "./drafts";

const stored = (key: string) => ({ a: 1, b: 2 })[key] ?? 0;

it("keeps what differs from the stored state", () => {
  expect(onlyEdits({ a: 1, b: 3 }, stored)).toEqual({ b: 3 });
});

it("keeps an entry set back to the stored state only while it is being sent", () => {
  expect(onlyEdits({ a: 1, b: 2 }, stored, { a: 5 })).toEqual({ a: 1 });
});

it("drops what was sent, not what replaced it", () => {
  expect(withoutSent({ a: 5, b: 6, c: 7 }, { a: 5, b: 1 })).toEqual({ b: 6, c: 7 });
});
