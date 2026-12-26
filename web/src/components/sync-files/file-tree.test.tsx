import { render, screen } from "@testing-library/react";
import { it } from "vitest";
import type { Device, Folder, Why } from "../../api/types";
import { pathTree } from "../../lib/path-tree";
import type { SyncFile } from "../../lib/sync-files";
import type { TreeContext } from "./context";
import { FileTree } from "./file-tree";

const device = { id: "deck", name: "steamdeck", online: true, managed: true } as Device;
const context: TreeContext = {
  why: { source: "device", mode: "receiveOnly", canRevert: true } as Why,
  folder: { id: "p", label: "P" } as Folder,
  device,
  devices: [device],
  ownChanges: 1,
  stopped: false,
  settled: () => false,
  onDone: () => {},
};
const version = { size: 1, modified: 1, deleted: false, changedBy: null };
/** Eine Datei, die nur noch kommt, oder eine, die es nur auf dem Gerät gibt. */
const file = (path: string, reason: "waiting" | "localOnly"): SyncFile => ({
  path,
  size: 1,
  ...(reason === "waiting" ? { device: "coming" } : { server: "gone" }),
  item: { path, reason, category: "normal", device: version, server: version, newer: null },
});

it("zeigt ein auffälliges Verzeichnis auch hinter 100 harmlosen", () => {
  const files = Array.from({ length: 120 }, (_, i) =>
    file(`d${String(i).padStart(3, "0")}/f.txt`, "waiting"),
  );
  const tree = pathTree([...files, file("z/meins.txt", "localOnly")]);
  render(<FileTree tree={tree} context={context} search="" />);
  screen.getByText("meins.txt");
});
