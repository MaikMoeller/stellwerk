import { describe, expect, it } from "vitest";
import type { Live } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { needKey, needs, urgent } from "./needs";

const now = 1_800_000_000;
const state = demoState(now);
const overview = {
  ...state,
  version: "0.1.0",
  hub: { syncthingId: "HUB", address: "tcp://nas.local:22001", freeBytes: null },
};
const live: Live = { ...demoLive(now), conflicts: state.conflicts, waiting: state.waiting };
/** The hub without the phone's open invitation. */
const settled = { ...live.hub, completion: {} };

describe("needs", () => {
  it("lists conflicts, then devices waiting for approval, errors, changes kept on a device and open invitations", () => {
    expect(needs(overview, live).map((n) => n.kind)).toEqual([
      "conflict",
      "waiting",
      "error",
      "kept",
      "invitation",
    ]);
  });

  it("is urgent with a conflict or an error, not with an invitation", () => {
    const all = needs(overview, live);
    expect(urgent(all)).toBe(true);
    expect(urgent(all.filter((n) => n.kind === "invitation" || n.kind === "waiting"))).toBe(false);
  });

  it("puts a server that runs out of space first", () => {
    const low = { ...overview, hub: { ...overview.hub, freeBytes: 3_200_000_000, lowSpace: true } };
    expect(needs(low, live)[0]).toEqual({ kind: "space", freeBytes: 3_200_000_000 });
  });

  it("names a device that only receives and keeps changes the others lack", () => {
    const kept = needs(overview, live).find((n) => n.kind === "kept");
    expect(kept?.kind === "kept" && [kept.folder.label, kept.device.name]).toEqual([
      "PAW Patrol World",
      "steamdeck",
    ]);
    // Files only the device has count for nothing.
    const deck = live.devices.steamdeck;
    const paw = deck?.folders.paw;
    if (!deck || !paw) throw new Error("demo without the Steamdeck");
    const onlyAdded: Live = {
      ...live,
      devices: {
        ...live.devices,
        steamdeck: { ...deck, folders: { paw: { ...paw, localChangesOnHub: 0 } } },
      },
    };
    expect(needs(overview, onlyAdded).some((n) => n.kind === "kept")).toBe(false);
  });

  it("names a folder whose changes are not noticed at once, unless it has an error anyway", () => {
    const quiet: Live = { ...live, conflicts: {}, waiting: [], hub: settled };
    const macbook = quiet.devices.macbook;
    const photos = macbook?.folders.photos;
    if (!macbook || !photos) throw new Error("demo without the MacBook's photos");
    const withPhotos = (extra: Partial<typeof photos>): Live => ({
      ...quiet,
      devices: { macbook: { ...macbook, folders: { photos: { ...photos, ...extra } } } },
    });
    const watchError = "too many open files";
    expect(needs(overview, withPhotos({ watchError }))).toMatchObject([
      { kind: "unwatched", device: "macbook", message: watchError },
    ]);
    const both = needs(overview, withPhotos({ watchError, error: "folder path missing" }));
    expect(both.map((n) => n.kind)).toEqual(["error"]);
  });

  it("adds the agents older than the Zentrale last, in one row, without unapproved ones or phones", () => {
    const last = needs({ ...overview, version: "99.0.0" }, live).at(-1);
    expect(last?.kind === "updates" && last.devices.map((d) => d.name)).toEqual(
      state.devices.filter((d) => d.approved && d.managed).map((d) => d.name),
    );
  });

  it("does not count an offline device as something to settle", () => {
    const quiet: Live = { ...live, conflicts: {}, waiting: [], devices: {}, hub: settled };
    expect(needs(overview, quiet)).toEqual([]);
    expect(state.devices.some((d) => !d.online)).toBe(true);
  });

  it("names a device whose agent never signed in", () => {
    const fresh = state.devices.map((d) => (d.online ? d : { ...d, lastSeen: null }));
    const quiet: Live = { ...live, conflicts: {}, waiting: [], devices: {}, hub: settled };
    expect(needs({ ...overview, devices: fresh }, quiet).map((n) => n.kind)).toEqual(["never"]);
  });

  it("lists the conflicts of a folder in one row, a file with two copies once", () => {
    const [first] = state.conflicts.projects ?? [];
    if (!first) throw new Error("demo without a conflict");
    const many = Array.from({ length: 400 }, (_, i) => ({ ...first, original: `${i % 399}.txt` }));
    const music = [{ ...first, original: "a.mp3" }];
    const listed = needs(overview, { ...live, conflicts: { projects: many, music } });
    const conflicts = listed.filter((n) => n.kind === "conflict");
    expect(conflicts.map((n) => [n.folder.id, n.files.length])).toEqual([
      ["projects", 399],
      ["music", 1],
    ]);
  });

  it("keys each case apart", () => {
    const keys = needs({ ...overview, version: "99.0.0" }, live).map(needKey);
    expect(new Set(keys).size).toBe(keys.length);
  });
});
