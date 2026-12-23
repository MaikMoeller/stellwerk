import { describe, expect, it } from "vitest";
import { hasTemplate, TEMPLATE_IDS, TEMPLATE_PATTERNS, withTemplate } from "./ignore-templates";

describe("withTemplate", () => {
  it("keeps exceptions of one's own in front, where Syncthing lets them win", () => {
    const lines = withTemplate(["!wichtig.tmp"], "temporary");
    expect(lines[0]).toBe("!wichtig.tmp");
    expect(lines).toContain("*.tmp");
  });

  it("repeats no line that is already there", () => {
    const lines = withTemplate(["node_modules", "*.log"], "development");
    expect(lines.filter((line) => line === "node_modules")).toHaveLength(1);
    expect(lines.slice(0, 2)).toEqual(["node_modules", "*.log"]);
  });

  it.each(TEMPLATE_IDS)("is complete afterwards: %s", (id) => {
    expect(hasTemplate([], id)).toBe(false);
    expect(hasTemplate([...TEMPLATE_PATTERNS[id]].slice(1), id)).toBe(false);
    expect(hasTemplate(withTemplate(["*.log"], id), id)).toBe(true);
  });
});
