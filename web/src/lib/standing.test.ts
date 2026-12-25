import { describe, expect, it } from "vitest";
import type { Completion, Device, FolderView, Live, Overview } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { cellState } from "./cell";
import { deviceState, folderIssues } from "./device-state";
import { filterFolders } from "./folder-list";
import { deviceSummary, folderBadge, folderErrors, shareStatus } from "./live";
import { needs } from "./needs";

// „In sync“ is a promise: never while something is missing or nobody knows. Music in the demo is
// complete on the server, workbench and laptop, and nothing else is going on in it.
const NOW = 1_800_000_000;
const REVISION = 12;

const found = <T extends { id: string }>(items: readonly T[], id: string): T => {
  const item = items.find((i) => i.id === id);
  if (!item) throw new Error(`demo without ${id}`);
  return item;
};

/** The demo with only Music on workbench, laptop and what `extra` adds. */
function music(devices: Partial<Record<string, Partial<Device>>> = {}, extra: string[] = []) {
  const state = demoState(NOW);
  const overview: Overview = {
    version: "0.1.0",
    revision: REVISION,
    hub: { syncthingId: "HUB", address: "tcp://hub:22001", freeBytes: null },
    devices: state.devices.map((d) => ({ ...d, ...devices[d.id] })),
    folders: state.folders.filter((f) => f.id === "music"),
    shares: [
      ...state.shares.filter((s) => s.folderId === "music"),
      ...extra.map((deviceId) => ({
        folderId: "music",
        deviceId,
        mode: "sendReceive" as const,
        path: "~/Music",
      })),
    ],
  };
  return { overview, device: (id: string) => found(overview.devices, id) };
}

function liveWith({
  hub = {},
  completion = {},
  own = {},
}: {
  hub?: Partial<FolderView>;
  completion?: Record<string, Completion>;
  own?: Partial<FolderView>;
} = {}): Live {
  const live = structuredClone(demoLive(NOW));
  Object.assign(live.hub.folders.music as FolderView, hub);
  Object.assign(live.hub.completion.music as object, completion);
  Object.assign(live.devices.laptop?.folders.music as FolderView, own);
  return live;
}

const everything = ({ overview, device }: ReturnType<typeof music>, live: Live | undefined) => ({
  badge: folderBadge(overview, live, "music").text,
  share: shareStatus(device("laptop"), live, "music", REVISION),
  summary: deviceSummary(overview, live, device("laptop")),
  state: deviceState(overview, live, device("laptop"), NOW).text,
});

it("says in sync when the server and every device have everything", () => {
  expect(Object.values(everything(music(), liveWith()))).toEqual(Array(4).fill("Synchron"));
});

describe("files the server cannot write (Syncthing counts them in `errors`, not in `error`)", () => {
  const { overview } = music();
  const live = liveWith({ hub: { errors: 5, needFiles: 5 } });

  it("are an error of the folder on the server", () => {
    expect(folderErrors(overview, live, "music")).toEqual([
      { deviceId: null, device: "Server", message: "5 Dateien nicht synchronisiert" },
    ]);
    expect(folderBadge(overview, live, "music")).toEqual({ tone: "warn", text: "Fehler" });
  });

  it("need the person", () => {
    expect(needs(overview, live)).toMatchObject([{ kind: "error", deviceId: null }]);
  });
});

it.each([
  [{ needFiles: 5 }, "Dem Server fehlen 5 Dateien"],
  [{ needFiles: 1 }, "Dem Server fehlt 1 Datei"],
  // Only directories or links are missing.
  [{ needItems: 2 }, "Dem Server fehlen 2 Dateien"],
  [{ state: "waiting" as const }, "Läuft"],
  [{ state: "error" as const }, "Fehler"],
  [{ state: "unknown" as const }, "Stand unbekannt"],
])("does not call a folder in sync that the server has like this: %o", (hub, text) => {
  expect(folderBadge(music().overview, liveWith({ hub }), "music").text).toBe(text);
});

describe("a device with an agent that has not taken the folder", () => {
  const offered: Completion = { percent: 0, needBytes: 9, needItems: 900, share: "offered" };
  const demo = music();
  const live = liveWith({ completion: { laptop: offered } });

  it("is being set up everywhere, not in sync", () => {
    expect(everything(demo, live)).toEqual({
      badge: "Wird eingerichtet",
      share: "Wird eingerichtet. Bleibt es dabei, steht der Grund unter „Aktivität“.",
      summary: "1 Ordner wird eingerichtet",
      state: "Wird eingerichtet",
    });
  });

  it("says so in its cell", () => {
    const [folder] = demo.overview.folders;
    if (!folder) throw new Error("no music");
    expect(cellState(demo.overview, live, new Map(), folder, demo.device("laptop"))).toMatchObject({
      setup: true,
      badge: "richtet ein",
    });
  });

  it("is found among what is not in sync", () => {
    const filter = { search: "", unsettled: true };
    expect(filterFolders(demo.overview, live, filter)).toHaveLength(1);
    expect(filterFolders(demo.overview, liveWith(), filter)).toHaveLength(0);
  });

  it("counts as being set up also before the server's Syncthing shares the folder with it", () => {
    const added = music({}, ["macbook"]);
    expect(folderBadge(added.overview, liveWith(), "music").text).toBe("Wird eingerichtet");
  });
});

describe("without the server's state", () => {
  it("claims nothing while it is loading or could not be loaded", () => {
    expect(Object.values(everything(music(), undefined))).toEqual(Array(4).fill("…"));
    const away = music({ laptop: { online: false } });
    expect(shareStatus(away.device("laptop"), undefined, "music", REVISION)).toBe("…");
    expect(deviceSummary(away.overview, undefined, away.device("laptop"))).toBe("…");
  });

  it("is unknown just after the server started", () => {
    const empty: Live = { ...demoLive(NOW), devices: {}, hub: { folders: {}, completion: {} } };
    expect(Object.values(everything(music(), empty))).toEqual(Array(4).fill("Stand unbekannt"));
  });
});

describe("a device that is offline", () => {
  const away = { online: false, lastSeen: NOW - 60 };

  it("keeps the folder from being in sync while it lacks something", () => {
    const { overview } = music({ laptop: away });
    const behind: Completion = { percent: 90, needBytes: 1, needItems: 3, share: "accepted" };
    expect(folderBadge(overview, liveWith(), "music").text).toBe("Synchron");
    expect(folderBadge(overview, liveWith({ completion: { laptop: behind } }), "music").text).toBe(
      "Wartet auf 1 Gerät",
    );
  });

  it("is not called complete when nothing ever came from it", () => {
    const { device } = music({ laptop: away });
    const never: Completion = { percent: 100, needBytes: 0, needItems: 0, share: "unknown" };
    const live = liveWith({ completion: { laptop: never } });
    expect(shareStatus(device("laptop"), live, "music", REVISION)).toBe(
      "Offline · Stand unbekannt",
    );
  });

  it("does not hold up a folder it has in full with a new revision, as after any rename", () => {
    const { overview } = music({ laptop: { ...away, appliedRev: REVISION - 1 } });
    expect(folderBadge(overview, liveWith(), "music").text).toBe("Synchron");
    const filter = { search: "", unsettled: true };
    expect(filterFolders(overview, liveWith(), filter)).toHaveLength(0);
  });

  it("does not make the folder in sync while only deletions are left (Syncthing: 95 %)", () => {
    const { overview, device } = music({ laptop: away });
    const deletions: Completion = { percent: 95, needBytes: 0, needItems: 0, share: "accepted" };
    const live = liveWith({ completion: { laptop: deletions } });
    expect(folderBadge(overview, live, "music").text).toBe("Wartet auf 1 Gerät");
    expect(shareStatus(device("laptop"), live, "music", REVISION)).toBe(
      "Offline · Löschungen stehen aus",
    );
    expect(deviceSummary(overview, live, device("laptop"))).toBe("Löschungen stehen aus");
  });

  describe("and took a folder without files (Syncthing says `unknown` once it is gone)", () => {
    const unknown: Completion = { percent: 100, needBytes: 0, needItems: 0, share: "unknown" };
    const empty = { globalFiles: 0, globalBytes: 0 };
    const live = liveWith({ hub: empty, own: empty, completion: { laptop: unknown } });
    const forgotten: Live = { ...live, devices: {} };

    it.each([
      ["it reported the folder", live, REVISION - 1, "Wartet, bis das Gerät online ist"],
      [
        "it applied the revision, and the server restarted since",
        forgotten,
        REVISION,
        "Offline · vollständig",
      ],
    ])("has everything: %s", (_why, state, appliedRev, status) => {
      const { overview, device } = music({ laptop: { ...away, appliedRev } });
      expect(folderBadge(overview, state, "music").text).toBe("Synchron");
      expect(deviceSummary(overview, state, device("laptop"))).toBe("Alles liegt auf dem Server");
      expect(shareStatus(device("laptop"), state, "music", REVISION)).toBe(status);
    });

    it("is waited for when it may never have heard of the folder, or is a phone", () => {
      const late = music({ laptop: { ...away, appliedRev: REVISION - 1 } });
      expect(folderBadge(late.overview, forgotten, "music").text).toBe("Wartet auf 1 Gerät");
      const phone = music({ laptop: { ...away, managed: false } });
      expect(folderBadge(phone.overview, live, "music").text).toBe("Wartet auf 1 Gerät");
    });
  });
});

it("names files a device cannot write, in its status as well", () => {
  const demo = music();
  const live = liveWith({ own: { errors: 2 } });
  expect(everything(demo, live)).toMatchObject({
    share: "Fehler: 2 Dateien nicht synchronisiert",
    summary: "Nicht synchron",
    state: "Fehler in 1 Ordner",
  });
  expect(folderIssues(demo.overview, live, demo.device("laptop"))).toHaveLength(1);
});
