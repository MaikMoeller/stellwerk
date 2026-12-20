import { describe, expect, it } from "vitest";
import { demoLive, demoState } from "../demo/fixtures";
import { statusParts } from "./status-line";

const now = 1_800_000_000;
const state = demoState(now);
const overview = {
  ...state,
  version: "0.1.0",
  hub: { syncthingId: "HUB", address: "tcp://nas.local:22001" },
};

describe("statusParts", () => {
  it("says who is online, who is offline the longest, folders, size and the revision", () => {
    expect(statusParts(overview, demoLive(now), now)).toEqual([
      "3 von 4 Geräten online",
      "office-pc seit 3 Tagen offline",
      "4 Ordner",
      expect.stringMatching(/ auf dem Server$/),
      "Revision 12",
      "1 Gerät wartet auf die neue Konfiguration",
    ]);
  });

  it("leaves the size out until the live status is there", () => {
    expect(statusParts(overview, undefined, now).some((p) => p.includes("Server"))).toBe(false);
  });
});
