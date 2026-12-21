import { describe, expect, it } from "vitest";
import type { Device, Why, WhyItem } from "../api/types";
import { demoState } from "../demo/fixtures";
import { demoWhy } from "../demo/why";
import {
  actionConsequence,
  type Context,
  dirName,
  fileName,
  hasReason,
  itemText,
  sizes,
  summarize,
} from "./why";

const now = 1_800_000_000;
const devices = demoState(now).devices;
const byId = (id: string): Device => {
  const found = devices.find((d) => d.id === id);
  if (!found) throw new Error(id);
  return found;
};
const deck: Context = { device: byId("steamdeck"), devices, localChanges: 2, missing: 2_000 };

/** The PAW Patrol case from the demo: the deck's own newer save, a file on its way, one only there. */
const paw = (reverted = false): Why =>
  demoWhy({
    folderId: "paw",
    deviceId: "steamdeck",
    mode: "receiveOnly",
    online: true,
    missing: 2,
    reverted,
    now,
    limit: 5_000,
  });

const save = (): WhyItem => {
  const found = paw().items.find((i) => i.reason === "keptLocal");
  if (!found) throw new Error("no save");
  return found;
};

describe("why a device is not at 100 %", () => {
  it("says first that the deck keeps its own save, and what that means", () => {
    const summary = summarize(paw(), deck);
    expect(summary.tone).toBe("warn");
    expect(summary.headline).toBe(
      "steamdeck hat eine eigene Fassung von GameProgression.sav und behält sie.",
    );
    expect(summary.detail).toContain("steamdeck empfängt nur");
    expect(summary.detail).toContain("bis du entscheidest");
    expect(summary.notes).toEqual([]);
  });

  it("recommends keeping the deck's save because it is the newer one", () => {
    expect(summarize(paw(), deck).actions).toEqual(["keepDevice", "useServer"]);
    const older: Why = {
      ...paw(),
      items: paw().items.map((i) => (i.reason === "keptLocal" ? { ...i, newer: "server" } : i)),
    };
    expect(summarize(older, deck).actions).toEqual(["useServer", "keepDevice"]);
    // Deleted on the deck: keeping that would delete it everywhere.
    const deleted: Why = { ...paw(), items: [{ ...save(), reason: "localDeleted" }] };
    expect(summarize(deleted, deck).actions).toEqual(["useServer", "keepDevice"]);
    // An agent too old to revert leaves only the mode.
    expect(summarize({ ...paw(), canRevert: false }, deck).actions).toEqual(["keepDevice"]);
  });

  it("explains the save with both dates and the direction", () => {
    const text = itemText(save(), deck);
    expect(text).toMatch(
      /^Auf steamdeck geändert \(\d+\.\d+\.\), neuer als die Fassung von workbench/,
    );
    expect(text).toContain("weder überschrieben noch weitergegeben");
    const older = itemText({ ...save(), newer: "server" }, deck);
    expect(older).toContain("aber die Fassung von workbench");
  });

  it("tells what each action does before it runs", () => {
    expect(actionConsequence("useServer", paw(), deck)).toBe(
      "steamdeck ersetzt alle 2 eigenen Änderungen in diesem Ordner durch die Fassung vom Server. " +
        "Stellwerk legt vorher Kopien auf steamdeck ab (im Ordner unter .stversions). " +
        "Auch Dateien, die es nur auf steamdeck gibt, werden dort entfernt; auch von ihnen bleibt eine Kopie.",
    );
    expect(actionConsequence("keepDevice", paw(), deck)).toMatch(
      /^Stellt steamdeck in diesem Ordner auf „Beides“/,
    );
  });

  it("says there is nothing to do while files are only on their way", () => {
    const after = summarize(paw(true), deck);
    expect(after.tone).toBe("info");
    expect(after.headline).toBe(
      "Nichts zu tun, läuft: 2.000 Dateien werden gerade nach steamdeck übertragen.",
    );
    expect(after.actions).toEqual([]);
    const offline = { ...deck, device: byId("office"), missing: 202 };
    const waiting = demoWhy({
      folderId: "projects",
      deviceId: "office",
      mode: "sendReceive",
      online: false,
      missing: 202,
      reverted: false,
      now,
      limit: 1_000,
    });
    const summary = summarize(waiting, offline);
    expect(summary.headline).toBe(
      "Nichts zu tun: 202 Dateien warten auf dem Server, bis office-pc wieder online ist.",
    );
    expect(summary.notes).toEqual([
      "office-pc ist offline. Das ist die Sicht des Servers; genauer weiß es nur das Gerät selbst.",
      "Die Liste zeigt 5 von 202 betroffenen Dateien. Weitere holt „Mehr Dateien laden“ unter der Liste.",
    ]);
    expect(summarize({ ...waiting, items: [], truncated: false }, offline).headline).toBe(
      "Nichts zu tun: office-pc hat alles.",
    );
  });

  it("says how many files a cut list shows of how many, and where to find more", () => {
    const office = { ...deck, device: byId("office"), missing: 202 };
    const cut = demoWhy({
      folderId: "projects",
      deviceId: "office",
      mode: "sendReceive",
      online: false,
      missing: 202,
      reverted: false,
      now,
      limit: 1_000,
    });
    const listed = cut.items.length;
    expect(listed).toBeLessThan(202);
    expect(summarize(cut, office).notes).toContain(
      `Die Liste zeigt ${listed} von 202 betroffenen Dateien. Weitere holt „Mehr Dateien laden“ unter der Liste.`,
    );
    expect(summarize(cut, { ...office, canLoadMore: false }).notes).toContain(
      `Die Liste zeigt ${listed} von 202 betroffenen Dateien; mehr zeigt Stellwerk hier nicht an.`,
    );
  });

  it("puts failures first and names what is missing", () => {
    const full: WhyItem = {
      ...save(),
      reason: "failed",
      category: "problem",
      failure: "noSpace",
      message: "no space left on device",
    };
    const summary = summarize({ ...paw(), items: [save(), full] }, deck);
    expect(summary.headline).toBe(
      "Auf steamdeck ist kein Platz mehr: 1 Datei kann nicht gespeichert werden.",
    );
    expect(summary.actions).toEqual([]);
    expect(itemText(full, deck)).toBe(
      "Kann auf steamdeck nicht gespeichert werden: Der Speicher ist voll.",
    );
  });

  it("shows exact bytes only where rounding would hide the difference", () => {
    const { device, server } = save();
    expect(sizes(device, server)).toEqual({ device: "145.092 B", server: "145.101 B" });
    if (!server) throw new Error("no server version");
    expect(sizes(device, { ...server, size: 2_000_000 })).toEqual({
      device: "145,1 KB",
      server: "2 MB",
    });
  });

  it("splits a path into file and directory", () => {
    expect(fileName("a/b/c.sav")).toBe("c.sav");
    expect(dirName("a/b/c.sav")).toBe("a/b/");
    expect(dirName("c.sav")).toBe("");
  });

  it("offers why below 100 % or with changes of its own", () => {
    expect(hasReason(99, 0)).toBe(true);
    expect(hasReason(100, 1)).toBe(true);
    expect(hasReason(100, 0)).toBe(false);
    expect(hasReason(undefined, 0)).toBe(false);
  });

  it("keeps what an offline device last reported instead of calling it a download", () => {
    const offline: Context = {
      ...deck,
      device: { ...byId("steamdeck"), online: false },
      lastKnown: { count: 1, at: Math.floor(Date.now() / 1000) - 2 * 60 * 60 },
    };
    const serverView: Why = {
      ...paw(),
      source: "server",
      items: [{ ...save(), reason: "waiting", category: "normal", device: null, newer: null }],
    };
    const summary = summarize(serverView, offline);
    expect(summary.tone).toBe("warn");
    expect(summary.headline).toBe(
      "steamdeck hatte zuletzt (vor 2 Std.) 1 eigene Datei, die es nicht weitergibt.",
    );
    expect(summary.actions).toEqual([]);
    expect(summary.notes[0]).toMatch(/^steamdeck ist offline/);
  });
});
