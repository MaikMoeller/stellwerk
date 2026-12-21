import { describe, expect, it } from "vitest";
import type { Live } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { deviceSummary, shareStatus, syncProgress } from "./live";
import { isWaiting } from "./matrix";
import { needs } from "./needs";
import { appFolderType, idStart, invitationText, knockAsWaiting, openInvitations } from "./phones";

const now = 1_800_000_000;
const state = demoState(now);
const overview = {
  ...state,
  version: "0.1.0",
  hub: { syncthingId: "HUB", address: "tcp://nas.local:22001", freeBytes: null },
};
const live: Live = { ...demoLive(now), pending: state.pending };
const pixel = state.devices.find((d) => d.id === "pixel");
if (!pixel) throw new Error("demo without the phone");

describe("phones without an agent", () => {
  it("compare the first two blocks of the Syncthing ID", () => {
    expect(idStart("P56IOI7-MZJNU2Y-IQGDREY-DM2MGTI")).toBe("P56IOI7-MZJNU2Y");
    const [knock] = state.pending;
    if (!knock) throw new Error("demo without a knock");
    expect(knockAsWaiting(knock)).toMatchObject({
      fingerprint: "MFZWI3D-BONSGYC",
      name: "Galaxy S25",
      os: "android",
    });
    expect(knockAsWaiting({ ...knock, name: "" }).name).toBe("Android-Handy");
  });

  it("never wait for a revision, the hub takes it for them", () => {
    expect(isWaiting({ ...pixel, online: false, appliedRev: null }, 12)).toBe(false);
    expect(isWaiting({ ...pixel, managed: true, online: false, appliedRev: null }, 12)).toBe(true);
  });

  it("show an open invitation instead of progress, which has not started", () => {
    expect(syncProgress(live, "documents", "pixel")).toBeUndefined();
    expect(shareStatus(pixel, live, "documents", 12)).toBe("Einladung offen – in der App annehmen");
    expect(shareStatus(pixel, live, "photos", 12)).toBe("Synchron");
    expect(deviceSummary(overview, live, pixel)).toBe("1 Einladung offen – in der App annehmen");
    expect(openInvitations(overview.devices, live, overview.shares)).toEqual([
      { device: pixel, folderId: "documents" },
    ]);
  });

  it("say whether the phone has seen the invitation", () => {
    expect(invitationText("offered", true)).toBe("Einladung offen – in der App annehmen");
    expect(invitationText("unknown", false)).toBe("Einladung wartet, bis das Handy sich verbindet");
    expect(invitationText("unknown", true)).toBeUndefined();
    expect(invitationText("accepted", false)).toBeUndefined();
  });

  it("name the folder type to pick in the app", () => {
    expect(appFolderType("sendOnly")).toBe("In der App: Ordnertyp „Nur senden“");
    expect(appFolderType("receiveOnly")).toBe("In der App: Ordnertyp „Nur empfangen“");
    expect(appFolderType("sendReceive")).toBe("In der App: Ordnertyp „Senden und Empfangen“");
  });

  it("need someone for a knock and an open invitation, never for an agent that never came", () => {
    const listed = needs(overview, { ...live, conflicts: {}, waiting: [] });
    expect(listed.map((n) => n.kind)).toEqual(["waiting", "error", "kept", "invitation"]);
    const neverSeen = { ...pixel, online: false, lastSeen: null };
    const quiet = needs({ ...overview, devices: [neverSeen] }, { ...live, pending: [] });
    expect(quiet.map((n) => n.kind)).not.toContain("never");
  });
});
