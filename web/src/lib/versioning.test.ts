import { describe, expect, it } from "vitest";
import { KEEP_DAYS, keepChoices, keepDays, keepWarning, versioningFor } from "./versioning";

describe("versioning", () => {
  it("reads and writes the days the hub keeps versions", () => {
    expect(keepDays({ type: "staggered", max_age_days: 365 })).toBe(365);
    expect(keepDays({ type: "none" })).toBe(0);
    expect(versioningFor(30)).toEqual({ type: "staggered", max_age_days: 30 });
    expect(versioningFor(0)).toEqual({ type: "none" });
  });

  it("offers the usual durations and keeps one set elsewhere", () => {
    expect(keepChoices(365)).toEqual(KEEP_DAYS);
    expect(keepChoices(14)).toEqual([0, 14, 30, 90, 365, 1095]);
  });

  it("warns before turning versions off or keeping them shorter", () => {
    expect(keepWarning(365, 0)).toBe("off");
    expect(keepWarning(365, 30)).toBe("shorter");
    expect(keepWarning(30, 365)).toBeNull();
    expect(keepWarning(0, 30)).toBeNull();
    expect(keepWarning(90, 90)).toBeNull();
  });
});
