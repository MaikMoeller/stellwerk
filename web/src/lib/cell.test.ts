import { describe, expect, it } from "vitest";
import type { Device, Folder, Overview } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { cellState, explainable } from "./cell";
import { cellKey, type Draft } from "./matrix";

// The demo: Photos arrives on workbench, which only receives it (72.4 %), office-pc is offline behind revision 12, the
// Steamdeck only receives PAW Patrol World, the phone pixel-9 has not accepted Documents in its app.
const NOW = 1_800_000_000;
const state = demoState(NOW);
const overview = state as unknown as Overview;
const live = demoLive(NOW);
const device = (id: string) => state.devices.find((d) => d.id === id) as Device;
const folder = (id: string) => state.folders.find((f) => f.id === id) as Folder;
const cell = (folderId: string, deviceId: string, draft: Draft = new Map()) =>
  cellState(overview, live, draft, folder(folderId), device(deviceId));

describe("cellState", () => {
  it("floors the progress of a device that is online", () => {
    const photos = cell("photos", "workbench");
    expect(photos).toMatchObject({ mode: "receiveOnly", progress: 72, badge: "72 %" });
    expect(explainable(photos)).toBe(true);
  });

  it("says an offline device behind the revision waits, with nothing to explain", () => {
    const office = cell("projects", "office");
    expect(office).toMatchObject({ waiting: true, progress: undefined, badge: "wartet" });
    expect(explainable(office)).toBe(false);
  });

  it("shows a changed cell as changed, without a label", () => {
    const draft = new Map([[cellKey("photos", "workbench"), "off" as const]]);
    expect(cell("photos", "workbench", draft)).toMatchObject({
      mode: "off",
      changed: true,
      badge: undefined,
    });
  });

  it("shows a cell that was saved elsewhere meanwhile like any other", () => {
    const draft = new Map([[cellKey("photos", "workbench"), "receiveOnly" as const]]);
    expect(cell("photos", "workbench", draft)).toMatchObject({ changed: false, badge: "72 %" });
  });

  it("marks an open invitation on a phone, with nothing to explain", () => {
    const documents = cell("documents", "pixel");
    expect(documents).toMatchObject({ invited: true, progress: undefined, badge: "Einladung" });
    expect(explainable(documents)).toBe(false);
    expect(cell("photos", "pixel")).toMatchObject({ invited: false, badge: undefined });
  });

  it("shows no invitation on a device with the agent, which takes folders itself", () => {
    // The hub offers Music, macbook's agent has not applied it yet (remoteState notSharing).
    const shared = {
      ...overview,
      shares: [
        ...overview.shares,
        { folderId: "music", deviceId: "macbook", mode: "sendReceive", path: "~/Music" },
      ],
    } as Overview;
    const offered = {
      ...live,
      hub: {
        ...live.hub,
        completion: {
          ...live.hub.completion,
          music: { macbook: { percent: 0, needBytes: 1, needItems: 1, share: "offered" as const } },
        },
      },
    };
    const music = cellState(shared, offered, new Map(), folder("music"), device("macbook"));
    expect(music).toMatchObject({ mode: "sendReceive", invited: false });
    expect(music.badge).not.toBe("Einladung");
  });

  it("has nothing to say about a folder that is not on the device", () => {
    expect(cell("music", "macbook")).toMatchObject({ mode: "off", badge: undefined, own: false });
  });
});
