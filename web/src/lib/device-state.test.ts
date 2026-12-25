import { describe, expect, it } from "vitest";
import type { Device, Live, Overview } from "../api/types";
import { DEMO_VERSION, demoLive, demoState } from "../demo/fixtures";
import { deviceMeta, deviceState, folderIssues, issueText, sortDevices } from "./device-state";
import { deviceSummary } from "./live";

// The demo: laptop fails 2 files in Documents, the Steamdeck keeps its own save in PAW Patrol
// World, office-pc is offline for 3 days, every agent but the Steamdeck's (this version) is 0.3.0. The
// phone pixel-9 (no agent) has Photos, and the invitation to Documents waits in its app.
const NOW = 1_800_000_000;
const DAY = 24 * 60 * 60;
const state = demoState(NOW);
const live = demoLive(NOW);
const overview = { ...state, version: DEMO_VERSION, hub: { address: "" } } as unknown as Overview;
const byId = (id: string) => state.devices.find((d) => d.id === id) as Device;
const text = (id: string, o: Overview = overview) => deviceState(o, live, byId(id), NOW).text;

describe("deviceState", () => {
  it("says first what needs someone", () => {
    expect(text("laptop")).toBe("Fehler in 1 Ordner");
    expect(text("steamdeck")).toBe("1 eigene Fassung");
    expect(text("workbench")).toBe("Update verfügbar");
    expect(text("office")).toBe("Offline seit 3 Tagen");
    expect(deviceState(overview, live, byId("pixel"), NOW)).toEqual({
      tone: "info",
      text: "Einladung offen",
      rank: 0,
    });
  });

  it("calls a phone whose invitations are accepted in sync, never due for an update", () => {
    const accepted = {
      ...live,
      hub: {
        ...live.hub,
        completion: {
          ...live.hub.completion,
          documents: {
            ...live.hub.completion.documents,
            pixel: { percent: 100, needBytes: 0, needItems: 0, share: "accepted" as const },
          },
        },
      },
    };
    expect(deviceState(overview, accepted, byId("pixel"), NOW).text).toBe("Synchron");
  });

  it("shows progress and sync once the agent is current", () => {
    const current = { ...overview, version: "0.3.0" };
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
    const current = { ...overview, version: "0.3.0" };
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
    expect(issues("pixel")).toEqual(["Documents: Einladung offen"]);
  });

  it("puts an error before changes of its own, so the card's one action goes to the error", () => {
    // laptop keeps 3 files of its own in Projects, which comes before Documents (2 errors).
    const laptop = live.devices.laptop as Live["devices"][string];
    const projects = laptop.folders.projects as Live["devices"][string]["folders"][string];
    const own: Live = {
      ...live,
      devices: {
        ...live.devices,
        laptop: {
          ...laptop,
          folders: { ...laptop.folders, projects: { ...projects, localChanges: 3 } },
        },
      },
    };
    const issues = folderIssues(overview, own, byId("laptop"));
    expect(issues.map((i) => `${i.label}: ${issueText(i)}`)).toEqual([
      "Documents: Fehler",
      "Projects: eigene Fassung",
    ]);
  });

  it("shows no invitation on a device with the agent, which takes folders itself", () => {
    // The hub offers Documents to macbook, whose agent has not applied it yet.
    const offered = {
      ...live,
      hub: {
        ...live.hub,
        completion: {
          ...live.hub.completion,
          documents: {
            ...live.hub.completion.documents,
            macbook: { percent: 0, needBytes: 1, needItems: 1, share: "offered" as const },
          },
        },
      },
    };
    expect(folderIssues(overview, offered, byId("macbook"))).toEqual([]);
    expect(deviceState(overview, offered, byId("macbook"), NOW).text).toBe("Update verfügbar");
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
      "pixel-9",
      "office-pc",
    ]);
  });

  it("puts a phone with an open invitation before the devices that are fine", () => {
    const current = { ...overview, version: "0.3.0" };
    const sorted = sortDevices(state.devices, (d) => deviceState(current, live, d, NOW).rank);
    expect(sorted.map((d) => d.name)).toEqual([
      "laptop",
      "steamdeck",
      "pixel-9",
      "workbench",
      "macbook",
      "office-pc",
    ]);
  });
});

describe("deviceMeta", () => {
  it("names system and agent", () => {
    expect(deviceMeta({ os: "linux", agentVersion: "0.1.8", managed: true })).toBe(
      "Linux · Agent 0.1.8",
    );
  });

  it("leaves the agent out for a device without one", () => {
    expect(deviceMeta({ os: "android", agentVersion: "", managed: true })).toBe("Android");
  });

  it("calls a phone without the agent what it runs", () => {
    expect(deviceMeta({ os: "android", agentVersion: "", managed: false })).toBe(
      "Android · Syncthing-Fork · ohne Agent",
    );
  });
});
