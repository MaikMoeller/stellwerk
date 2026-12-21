import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { Device, Folder, Live, Overview } from "../api/types";
import { MatrixCell } from "./matrix-cell";

const folder = { id: "f1", label: "Projekte" } as Folder;
const device = (patch: Partial<Device>) =>
  ({ id: "d1", name: "laptop", approved: true, online: true, appliedRev: 3, ...patch }) as Device;
const overview = (d: Device) =>
  ({
    revision: 3,
    devices: [d],
    folders: [folder],
    shares: [{ folderId: "f1", deviceId: "d1", mode: "sendReceive", path: "/home/p" }],
  }) as unknown as Overview;
// Der Hub teilt den Ordner, das Gerät hat ihn (noch) nicht in seiner Konfiguration.
const live = {
  devices: {},
  hub: {
    folders: {},
    completion: {
      f1: { d1: { percent: 0, needBytes: 10, needItems: 3, share: "offered" } },
    },
  },
} as unknown as Live;

const show = (d: Device) =>
  render(
    <table>
      <tbody>
        <tr>
          <MatrixCell
            overview={overview(d)}
            live={live}
            folder={folder}
            device={d}
            draft={new Map()}
            onCycle={() => {}}
            onWhy={() => {}}
          />
        </tr>
      </tbody>
    </table>,
  );

describe("MatrixCell", () => {
  it("marks an open invitation on a phone without an agent", () => {
    show(device({ name: "pixel", managed: false }));
    expect(screen.getByText("Einladung")).toBeTruthy();
  });

  it("shows no phone invitation on a device with the agent, which takes folders itself", () => {
    show(device({ managed: true }));
    expect(screen.queryByText("Einladung")).toBeNull();
  });
});
