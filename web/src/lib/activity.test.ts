import { describe, expect, it } from "vitest";
import { groupByDay } from "./activity";

const at = (iso: string) => ({ at: new Date(iso).getTime() / 1000 });

describe("groupByDay", () => {
  const now = new Date(2026, 11, 20, 18, 0);
  const local = (d: number, h: number, min: number) =>
    at(new Date(2026, 11, d, h, min).toISOString());

  it("puts events under their local day, today and yesterday counted", () => {
    const groups = groupByDay([local(20, 9, 0), local(19, 23, 59), local(17, 8, 0)], now);
    expect(groups.map((g) => [g.day, g.daysAgo])).toEqual([
      ["2026-12-20", 0],
      ["2026-12-19", 1],
      ["2026-12-17", 3],
    ]);
  });

  it("shows a time only where it changes within a day", () => {
    const [today] = groupByDay([local(20, 9, 5), local(20, 9, 5), local(20, 8, 0)], now);
    expect(today?.items.map((i) => i.showTime)).toEqual([true, false, true]);
  });
});
