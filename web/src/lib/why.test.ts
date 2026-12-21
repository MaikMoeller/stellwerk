import { describe, expect, it } from "vitest";
import type { Device, FolderView, Live, Why, WhyItem } from "../api/types";
import { demoLive, demoState } from "../demo/fixtures";
import { demoWhy } from "../demo/why";
import {
  actionsFor,
  allSynced,
  consequence,
  countLabel,
  deviceNotes,
  fileName,
  hasReason,
  missingText,
  ownChanges,
  reasonText,
  sizes,
} from "./why";

const now = 1_800_000_000;
const devices = demoState(now).devices;
const byId = (id: string): Device => {
  const found = devices.find((d) => d.id === id);
  if (!found) throw new Error(id);
  return found;
};
const deck = byId("steamdeck");

/** The PAW Patrol case from the demo: the deck's own newer save, files on their way, one only there. */
const paw: Why = demoWhy({
  folderId: "paw",
  deviceId: "steamdeck",
  mode: "receiveOnly",
  online: true,
  missing: 2,
  reverted: false,
  now,
  limit: 5_000,
});
const save = (patch: Partial<WhyItem> = {}): WhyItem => {
  const found = paw.items.find((i) => i.reason === "keptLocal");
  if (!found) throw new Error("no save");
  return { ...found, ...patch };
};
const only = (...items: WhyItem[]): Why => ({ ...paw, items });

describe("the reason for a file", () => {
  const text = (patch: Partial<WhyItem>, device = deck) => reasonText(save(patch), device, devices);

  it("is a few plain words for every reason", () => {
    expect(text({})).toBe(
      "auf steamdeck geändert · wird nicht weitergegeben, weil steamdeck nur empfängt",
    );
    expect(text({ reason: "localDeleted" })).toBe(
      "auf steamdeck gelöscht · wird nicht weitergegeben, weil steamdeck nur empfängt",
    );
    expect(text({ reason: "localOnly" })).toBe(
      "nur auf steamdeck · wird nicht weitergegeben, weil steamdeck nur empfängt",
    );
    expect(text({ reason: "transferring" })).toBe("wird gerade übertragen");
    expect(text({ reason: "deletePending" })).toBe(
      "von workbench gelöscht · wird auf steamdeck noch gelöscht",
    );
    expect(text({ reason: "ignored" })).toBe("auf steamdeck ausgeschlossen · kommt dort nicht an");
  });

  it("says when a waiting file comes", () => {
    expect(text({ reason: "waiting" })).toBe("wartet auf die Übertragung");
    expect(text({ reason: "waiting" }, byId("office"))).toBe(
      "kommt, sobald office-pc wieder online ist",
    );
  });

  it("names what went wrong", () => {
    expect(text({ reason: "failed", failure: "noPermission" })).toBe(
      "keine Schreibrechte auf steamdeck",
    );
    expect(text({ reason: "failed", failure: "noSpace" })).toBe(
      "kein Speicherplatz mehr auf steamdeck",
    );
    expect(text({ reason: "failed", failure: "other", message: "file in use" })).toBe(
      "Fehler auf steamdeck: file in use",
    );
  });

  it("does not claim that a side lacks a file it may still have", () => {
    expect(missingText(save({ reason: "waiting" }), "device")).toBe("noch nicht da");
    expect(missingText(save({ reason: "deletePending" }), "device")).toBe("noch da");
    expect(missingText(save({ reason: "localOnly" }), "server")).toBe("nicht vorhanden");
  });

  it("says a file is still there when deleting it failed", () => {
    // Die Liste dessen, was dem Gerät fehlt, nennt nur den Stand vom Server: dort gelöscht.
    const { server } = save();
    if (!server) throw new Error("no server version");
    const failed = save({
      reason: "failed",
      failure: "noPermission",
      device: null,
      server: { ...server, size: 0, deleted: true },
    });
    expect(missingText(failed, "device")).toBe("noch da");
    expect(missingText({ ...failed, server }, "device")).toBe("noch nicht da");
  });
});

describe("what holds for the whole device", () => {
  const own = (patch: Partial<FolderView>): FolderView => ({
    state: "idle",
    globalFiles: 1,
    globalBytes: 1,
    needFiles: 0,
    needBytes: 0,
    errors: 0,
    ...patch,
  });
  const server: Why = { ...paw, source: "server" };

  it("is nothing while the device answers", () => {
    expect(deviceNotes(paw, deck, own({}), now)).toEqual([]);
  });

  it("says since when it is offline, and what it last reported of its own", () => {
    expect(deviceNotes(server, byId("office"), undefined, now)).toEqual([
      "office-pc ist seit 3 Tagen offline · nur Sicht des Servers",
    ]);
    const offline = { ...deck, online: false, lastSeen: now - 7_200 };
    expect(
      deviceNotes(server, offline, own({ localChangesOnHub: 1, localChanges: 4 }), now),
    ).toEqual([
      "steamdeck ist seit 2 Std. offline · nur Sicht des Servers",
      "zuletzt 1 eigene Änderung, die nicht weitergegeben wird",
    ]);
  });

  it("says why an online device did not answer", () => {
    expect(deviceNotes(server, deck, undefined, now)).toEqual([
      "Der Agent auf steamdeck ist zu alt · nur Sicht des Servers",
    ]);
    expect(deviceNotes({ ...server, deviceError: "timeout" }, deck, undefined, now)).toEqual([
      "steamdeck antwortet nicht · nur Sicht des Servers",
    ]);
    expect(deviceNotes(server, { ...deck, managed: false }, undefined, now)).toEqual([
      "Auf steamdeck läuft kein Agent · nur Sicht des Servers",
    ]);
  });

  it("names the device's own changes whenever it could not be asked", () => {
    // Files only the device has are unknown to the server: 0 on the hub, 2 on the device.
    const offline = { ...deck, online: false, lastSeen: now - 7_200 };
    const onlyThere = own({ localChangesOnHub: 0, localChanges: 2 });
    const note = "zuletzt 2 eigene Änderungen, die nicht weitergegeben werden";
    expect(deviceNotes(server, offline, onlyThere, now)).toContain(note);
    expect(deviceNotes({ ...server, deviceError: "timeout" }, deck, onlyThere, now)).toEqual([
      "steamdeck antwortet nicht · nur Sicht des Servers",
      note,
    ]);
  });

  it("is in sync without files only when nothing else is reported", () => {
    const changed = own({ localChangesOnHub: 0, localChanges: 2 });
    expect(allSynced(server, deck, changed)).toBe(false);
    expect(allSynced(server, deck, own({ localChanges: 0 }))).toBe(true);
    expect(allSynced(server, deck, undefined)).toBe(true);
    // The device answered: its list counts, the status may lag behind it.
    expect(allSynced(paw, deck, changed)).toBe(true);
    expect(allSynced(paw, deck, own({ error: "folder path missing" }))).toBe(false);
  });

  it("names an error that stopped the folder there", () => {
    expect(deviceNotes(paw, deck, own({ error: "folder path missing" }), now)).toEqual([
      "Fehler: folder path missing",
    ]);
  });
});

describe("the actions", () => {
  it("are offered only for a change of the device's own, where it only receives", () => {
    expect(actionsFor(save(), paw)).toEqual(["useDevice", "useServer"]);
    expect(actionsFor(save({ reason: "localDeleted" }), paw)).toEqual(["useDevice", "useServer"]);
    expect(actionsFor(save({ reason: "waiting" }), paw)).toEqual([]);
    expect(actionsFor(save({ reason: "failed" }), paw)).toEqual([]);
    expect(actionsFor(save(), { ...paw, mode: "sendReceive" })).toEqual([]);
    expect(actionsFor(save(), { ...paw, canRevert: false })).toEqual(["useDevice"]);
  });

  it("count every own change in the folder, also beyond the listed ones", () => {
    const live = demoLive(now);
    expect(ownChanges(paw, live, "paw", "steamdeck")).toBe(2);
    const reported = live.devices.steamdeck?.folders.paw;
    if (!reported) throw new Error("no folder");
    const more: Live = {
      ...live,
      devices: { steamdeck: { at: now, folders: { paw: { ...reported, localChanges: 900 } } } },
    };
    expect(ownChanges(paw, more, "paw", "steamdeck")).toBe(900);
    expect(ownChanges(paw, undefined, "paw", "steamdeck")).toBe(2);
  });

  it("say before they run what happens to how many files", () => {
    expect(consequence("useDevice", paw, "steamdeck", 2)).toBe(
      "Betrifft 2 Dateien in diesem Ordner. steamdeck steht in diesem Ordner danach auf „Beides“: " +
        "Seine Änderungen gehen an alle Geräte, auch künftige. " +
        "Der bisherige Stand bleibt als Konfliktkopie erhalten.",
    );
    expect(consequence("useServer", paw, "steamdeck", 2)).toBe(
      "Betrifft 2 Dateien in diesem Ordner. steamdeck ersetzt alle eigenen Änderungen in diesem " +
        "Ordner durch den Stand vom Server; geänderte und neue Dateien werden vorher auf steamdeck " +
        "gesichert. Dateien, die es nur auf steamdeck gibt, werden dort entfernt.",
    );
  });

  it("warn where the device's version would lose, or a deletion spread", () => {
    expect(consequence("useDevice", only(save({ newer: "server" })), "steamdeck", 1)).toContain(
      "Bei 1 Datei ist der Stand vom Server neuer: Dort gilt er weiter",
    );
    const deleted = only(save({ reason: "localDeleted" }));
    expect(consequence("useDevice", deleted, "steamdeck", 1)).toContain(
      "Was auf steamdeck gelöscht wurde, wird überall gelöscht.",
    );
    expect(consequence("useDevice", deleted, "steamdeck", 1)).not.toContain("Konfliktkopie");
  });
});

describe("small texts", () => {
  it("show exact bytes only where rounding would hide the difference", () => {
    const { device, server } = save();
    expect(sizes(device, server)).toEqual({ device: "145.092 B", server: "145.101 B" });
    if (!server) throw new Error("no server version");
    expect(sizes(device, { ...server, size: 2_000_000 })).toEqual({
      device: "145,1 KB",
      server: "2 MB",
    });
  });

  it("count in singular and plural", () => {
    expect([1, 2].map((n) => countLabel("coming", n))).toEqual(["kommt noch", "kommen noch"]);
    expect([1, 2].map((n) => countLabel("gone", n))).toEqual(["fehlt", "fehlen"]);
    expect([1, 2].map((n) => countLabel("conflict", n))).toEqual([
      "Konfliktkopie",
      "Konfliktkopien",
    ]);
  });

  it("take the name of a file from its path", () => {
    expect(fileName("a/b/c.sav")).toBe("c.sav");
    expect(fileName("c.sav")).toBe("c.sav");
  });

  it("offer the files below 100 % or with changes of its own", () => {
    expect(hasReason(99, 0)).toBe(true);
    expect(hasReason(100, 1)).toBe(true);
    expect(hasReason(100, 0)).toBe(false);
    expect(hasReason(undefined, 0)).toBe(false);
  });
});
