import { describe, expect, it } from "vitest";
import type { Device, Overview } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { deviceMeta, deviceState, folderIssues, issueText, sortDevices } from "./device-state";
import { deviceSummary } from "./live";

// The demo: laptop fails 2 files in Documents, the Steamdeck keeps its own save in PAW Patrol
// World, office-pc is offline for 3 days, every agent but the Steamdeck's (0.1.18) is 0.1.0.
const NOW = 1_800_000_000;
const DAY = 24 * 60 * 60;
const state = demoState(NOW);
const live = demoLive(NOW);
const overview = { ...state, version: "0.1.8", hub: { address: "" } } as unknown as Overview;
const byId = (id: string) => state.devices.find((d) => d.id === id) as Device;
const text = (id: string, o: Overview = overview) => deviceState(o, live, byId(id), NOW).text;

describe("deviceState", () => {
  it("says first what needs someone", () => {
    expect(text("laptop")).toBe("Fehler in 1 Ordner");
    expect(text("steamdeck")).toBe("1 eigene Fassung");
    expect(text("workbench")).toBe("Update verfügbar");
    expect(text("office")).toBe("Offline seit 3 Tagen");
  });

  it("shows progress and sync once the agent is current", () => {
    const current = { ...overview, version: "0.1.0" };
    expect(text("workbench", current)).toBe("Läuft · 72 %");
    expect(text("macbook", current)).toBe("Synchron");
  });

  it("calls a device with only deletions left in sync, as its status line does", () => {
    // Syncthing reports 95 % when nothing is left to fetch but deletions (lib/model/model.go,
    // setCompletionPct); needItems leaves the deletions out.
    const deletions = {
      ...live,
      hub: {
        ...live.hub,
        completion: {
          ...live.hub.completion,
          photos: {
            ...live.hub.completion.photos,
            workbench: { percent: 95, needBytes: 0, needItems: 0 },
          },
        },
      },
    };
    const current = { ...overview, version: "0.1.0" };
    const workbench = byId("workbench");
    expect(deviceSummary(current, deletions, workbench)).toBe("Synchron");
    expect(deviceState(current, deletions, workbench, NOW).text).toBe("Synchron");
  });

  it("calls a blocked device blocked, whatever else holds", () => {
    const blocked = { ...byId("laptop"), approved: false };
    expect(deviceState(overview, live, blocked, NOW)).toEqual({
      tone: "neutral",
      text: "Gesperrt",
      rank: 0,
    });
  });

  it("calls an offline device that was never seen just offline", () => {
    const never = { ...byId("office"), lastSeen: null };
    expect(deviceState(overview, live, never, NOW + DAY).text).toBe("Offline");
  });
});

describe("folderIssues", () => {
  it("names the folders with a problem and what it is", () => {
    const issues = (id: string) =>
      folderIssues(overview, live, byId(id)).map((i) => `${i.label}: ${issueText(i)}`);
    expect(issues("laptop")).toEqual(["Documents: Fehler"]);
    expect(issues("steamdeck")).toEqual(["PAW Patrol World: eigene Fassung"]);
    expect(issues("macbook")).toEqual([]);
  });
});

describe("sortDevices", () => {
  it("puts problems first, then online, then offline, else keeps the order", () => {
    const sorted = sortDevices(state.devices, (d) => deviceState(overview, live, d, NOW).rank);
    expect(sorted.map((d) => d.name)).toEqual([
      "workbench",
      "laptop",
      "macbook",
      "steamdeck",
      "office-pc",
    ]);
  });
});

describe("deviceMeta", () => {
  it("names system and agent", () => {
    expect(deviceMeta({ os: "linux", agentVersion: "0.1.8" })).toBe("Linux · Agent 0.1.8");
  });

  it("leaves the agent out for a device without one", () => {
    expect(deviceMeta({ os: "android", agentVersion: "" })).toBe("Android");
  });
});
