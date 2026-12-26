import { describe, expect, it } from "vitest";
import type { Live } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { deviceState } from "./device-state";
import { deviceSummary, folderBadge, shareStatus } from "./live";
import { needKey, needs, urgent } from "./needs";

const now = 1_800_000_000;
const state = demoState(now);
const overview = {
  ...state,
  version: "0.1.0",
  hub: { syncthingId: "HUB", address: "tcp://nas.local:22001", freeBytes: null },
};
/** Nothing else to settle than what a test adds. */
const quiet: Live = { ...demoLive(now), conflicts: {}, waiting: [], pending: [] };
const failing = (applyErrors: Live["applyErrors"]): Live => ({ ...quiet, applyErrors });
const macbook = state.devices.find((d) => d.id === "macbook");
if (!macbook?.online) throw new Error("fixtures changed");

const about = (live: Live, deviceId: string) =>
  needs(overview, live).filter(
    (n) =>
      (n.kind === "error" && n.deviceId === deviceId) ||
      (n.kind === "device" && n.device.id === deviceId),
  );

describe("what a device could not apply", () => {
  it("is an error of the folder, not in sync", () => {
    const live = failing({ macbook: { folders: { photos: "no such directory" } } });
    expect(deviceSummary(overview, quiet, macbook)).toBe("Synchron");
    expect(deviceSummary(overview, live, macbook)).toBe("Nicht synchron");
    expect(deviceState(overview, live, macbook, now).tone).toBe("danger");
    expect(folderBadge(overview, live, "photos")).toEqual({ tone: "warn", text: "Fehler" });
    expect(shareStatus(macbook, live, "photos", overview.revision)).toContain("no such directory");
    expect(about(live, "macbook")).toMatchObject([
      { kind: "error", folder: { id: "photos" }, message: "no such directory" },
    ]);
  });

  it("is one row when it is about the whole device, whatever folders it has", () => {
    const live = failing({ macbook: { folders: {}, device: "Syncthing does not answer" } });
    expect(shareStatus(macbook, live, "photos", overview.revision)).toContain("does not answer");
    expect(folderBadge(overview, live, "documents").text).toBe("Fehler");
    const rows = about(live, "macbook");
    expect(rows).toMatchObject([{ kind: "device", message: "Syncthing does not answer" }]);
    expect(urgent(rows)).toBe(true);
    expect(rows.map(needKey)).toEqual(["device-macbook"]);
  });

  it("leaves the folders alone when it is about one the device should not have any more", () => {
    const live = failing({ macbook: { folders: {}, other: "Folder x: still in use" } });
    expect(deviceSummary(overview, live, macbook)).toBe("Synchron");
    expect(about(live, "macbook")).toMatchObject([{ kind: "device" }]);
  });

  it("says nothing while the device is offline or blocked", () => {
    const applyErrors = { macbook: { folders: { photos: "a" }, device: "b", other: "c" } };
    for (const change of [{ online: false }, { approved: false }]) {
      const devices = state.devices.map((d) => (d.id === "macbook" ? { ...d, ...change } : d));
      const rows = needs({ ...overview, devices }, failing(applyErrors));
      expect(
        rows.some((n) => n.kind === "device" || (n.kind === "error" && n.deviceId === "macbook")),
      ).toBe(false);
    }
  });
});
