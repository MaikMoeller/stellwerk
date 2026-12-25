import { Link } from "@tanstack/react-router";
import { Database } from "lucide-react";
import { type CSSProperties, memo } from "react";
import type { Device, Folder, Overview } from "../api/types";
import { matrixRow } from "../lib/cell";
import { deviceStatus, nowSeconds } from "../lib/format";
import { type CellMode, type Draft, draftOf } from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { DeviceIcon, StatusDot } from "./device-icon";
import { MatrixCell } from "./matrix-cell";
import { Badge } from "./ui/card";
import { useLive } from "./use-live";

/** Pixels: the least width of the folder column, and the width of every other one. With these the
    server and six devices fit into the page (at most 1200 px wide). */
const FOLDER_WIDTH = 220;
const DEVICE_WIDTH = 138;

/** At least as high as the head that stays on top: what gets the focus stops below it. */
const HEAD_HEIGHT = 80;

/** The matrix as a table, from a small tablet on. */
export function MatrixTable({
  overview,
  folders,
  devices,
  draft,
  onSet,
}: {
  overview: Overview;
  folders: readonly Folder[];
  devices: readonly Device[];
  draft: Draft;
  onSet: (folderId: string, deviceId: string, mode: CellMode) => void;
}) {
  // The folder column stays while the devices scroll sideways, as on a phone held sideways;
  // the shadow on its edge says there is more. The fixed layout keeps every device equally wide,
  // whatever its name; the folder column takes the rest. A long matrix scrolls in its own box, so
  // that the device names stay on top and the scrollbar for more devices stays in sight.
  return (
    <div
      className="scrollbar-devices max-h-[max(20rem,calc(100dvh-9rem))] overflow-auto"
      style={
        {
          "--fixed-column": `${FOLDER_WIDTH}px`,
          scrollPaddingLeft: FOLDER_WIDTH,
          scrollPaddingTop: HEAD_HEIGHT,
        } as CSSProperties
      }
    >
      <table
        className="w-full table-fixed border-separate border-spacing-0 text-left"
        style={{ minWidth: FOLDER_WIDTH + DEVICE_WIDTH * (devices.length + 1) }}
        aria-label={m.matrix_label()}
      >
        <colgroup>
          <col />
          <col style={{ width: DEVICE_WIDTH }} />
          {devices.map((device) => (
            <col key={device.id} style={{ width: DEVICE_WIDTH }} />
          ))}
        </colgroup>
        <MatrixHead devices={devices} />
        <tbody>
          {folders.map((folder) => (
            <FolderRow
              key={folder.id}
              overview={overview}
              folder={folder}
              devices={devices}
              draft={draftOf(draft, folder.id)}
              onSet={onSet}
            />
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** The folder column, fixed while the devices scroll under it. */
const STICKY =
  "sticky left-0 z-10 shadow-[inset_-1px_0_0_var(--line),6px_0_8px_-6px_rgb(0_0_0/0.18)]";

function MatrixHead({ devices }: { devices: readonly Device[] }) {
  // The time a device was last seen goes on without a change of the overview.
  const seen = useLive(() => devices.map((device) => deviceStatus(device, nowSeconds())));
  return (
    <thead className="sticky top-0 z-20 bg-subtle *:*:border-b *:*:border-border">
      <tr>
        <th
          scope="col"
          className={cn(
            STICKY,
            "bg-subtle px-5 py-3 align-bottom text-xs font-medium text-muted-foreground",
          )}
        >
          {m.matrix_folder_column()}
        </th>
        <th scope="col" className="border-l border-muted px-2.5 py-3 font-normal">
          <div className="flex items-center gap-1.5 font-medium">
            <Database className="size-3.5" aria-hidden="true" />
            <span className="font-mono text-[13px]">{m.server()}</span>
          </div>
          <div className="flex items-center gap-1.5 text-xs whitespace-nowrap text-muted-foreground">
            <StatusDot online />
            {m.matrix_hub_status()}
          </div>
        </th>
        {devices.map((device, i) => (
          <th key={device.id} scope="col" className="border-l border-muted px-2.5 py-3 font-normal">
            <div className="flex items-center gap-1.5 font-medium">
              <DeviceIcon kind={device.kind} />
              <span className="truncate font-mono text-[13px]" title={device.name}>
                {device.name}
              </span>
            </div>
            <div className="flex items-center gap-1.5 text-xs whitespace-nowrap text-muted-foreground">
              <StatusDot online={device.online} />
              {seen[i]}
            </div>
          </th>
        ))}
      </tr>
    </thead>
  );
}

/**
 * A row reads the live state itself and draws again only when something in it changed: with 200
 * folders on 50 devices, drawing all of them for every update would keep the browser busy for
 * seconds.
 */
const FolderRow = memo(function FolderRow({
  overview,
  folder,
  devices,
  draft,
  onSet,
}: {
  overview: Overview;
  folder: Folder;
  devices: readonly Device[];
  draft: Draft;
  onSet: (folderId: string, deviceId: string, mode: CellMode) => void;
}) {
  const { id, label, badge, subline, cells } = useLive((live) =>
    matrixRow(overview, live, draft, folder, devices),
  );
  return (
    <tr className="group hover:bg-subtle *:border-b *:border-muted">
      <th
        scope="row"
        className={cn(STICKY, "bg-background px-5 py-3 font-normal group-hover:bg-subtle")}
      >
        <div className="flex flex-col gap-0.5">
          <div className="flex flex-wrap items-center gap-2">
            <Link
              to="/folders/$folderId"
              params={{ folderId: id }}
              className="min-w-0 font-medium wrap-anywhere hover:underline"
            >
              {label}
            </Link>
            <Badge tone={badge.tone}>{badge.text}</Badge>
          </div>
          <span className="text-xs text-muted-foreground">{subline}</span>
        </div>
      </th>
      <td className="border-l border-muted p-2">
        <div
          className="flex h-9 w-full items-center justify-center gap-1.5 rounded-md border border-border bg-muted text-[13px] font-medium"
          title={m.matrix_hub_cell_title({ folder: label })}
        >
          <Database className="size-3.5" aria-hidden="true" />
          {m.matrix_hub_cell()}
        </div>
      </td>
      {cells.map((cell) => (
        <MatrixCell key={cell.deviceId} folderId={id} folder={label} cell={cell} onSet={onSet} />
      ))}
    </tr>
  );
});
