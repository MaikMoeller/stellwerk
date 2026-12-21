import { Link } from "@tanstack/react-router";
import { Database } from "lucide-react";
import type { Device, Folder, Live, Overview } from "../api/types";
import { deviceStatus, nowSeconds } from "../lib/format";
import { folderBadge, folderSubline } from "../lib/live";
import type { Draft } from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { DeviceIcon, StatusDot } from "./device-icon";
import { MatrixCell } from "./matrix-cell";
import { Badge } from "./ui/card";

/** The matrix as a table, from a small tablet on. */
export function MatrixTable({
  overview,
  live,
  devices,
  draft,
  onCycle,
  onWhy,
}: {
  overview: Overview;
  live: Live | undefined;
  devices: readonly Device[];
  draft: Draft;
  onCycle: (folderId: string, deviceId: string) => void;
  onWhy: (folderId: string, deviceId: string) => void;
}) {
  // The folder column stays while the devices scroll sideways, as on a phone held sideways;
  // the shadow on its edge says there is more.
  return (
    <div className="hidden overflow-x-auto sm:block">
      <table className="w-full min-w-fit border-collapse text-left" aria-label={m.matrix_label()}>
        <colgroup>
          <col className="min-w-[220px]" />
          <col className="w-[136px] min-w-[136px]" />
          {devices.map((device) => (
            <col key={device.id} className="w-[136px] min-w-[136px]" />
          ))}
        </colgroup>
        <MatrixHead devices={devices} />
        <tbody>
          {overview.folders.map((folder) => (
            <FolderRow
              key={folder.id}
              overview={overview}
              live={live}
              folder={folder}
              devices={devices}
              draft={draft}
              onCycle={onCycle}
              onWhy={onWhy}
            />
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** The folder column, fixed while the devices scroll under it. */
const STICKY =
  "sticky left-0 z-10 shadow-[inset_-1px_0_0_var(--border),6px_0_8px_-6px_rgb(0_0_0/0.18)]";

function MatrixHead({ devices }: { devices: readonly Device[] }) {
  const now = nowSeconds();
  return (
    <thead className="border-b border-border bg-subtle">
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
        {devices.map((device) => (
          <th key={device.id} scope="col" className="border-l border-muted px-2.5 py-3 font-normal">
            <div className="flex items-center gap-1.5 font-medium">
              <DeviceIcon kind={device.kind} />
              <span className="truncate font-mono text-[13px]">{device.name}</span>
            </div>
            <div className="flex items-center gap-1.5 text-xs whitespace-nowrap text-muted-foreground">
              <StatusDot online={device.online} />
              {deviceStatus(device, now)}
            </div>
          </th>
        ))}
      </tr>
    </thead>
  );
}

function FolderRow({
  overview,
  live,
  folder,
  devices,
  draft,
  onCycle,
  onWhy,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
  devices: readonly Device[];
  draft: Draft;
  onCycle: (folderId: string, deviceId: string) => void;
  onWhy: (folderId: string, deviceId: string) => void;
}) {
  const badge = folderBadge(overview, live, folder.id);
  return (
    <tr className="group border-b border-muted hover:bg-subtle">
      <th
        scope="row"
        className={cn(STICKY, "bg-background px-5 py-3 font-normal group-hover:bg-subtle")}
      >
        <div className="flex flex-col gap-0.5">
          <div className="flex flex-wrap items-center gap-2">
            <Link
              to="/folders/$folderId"
              params={{ folderId: folder.id }}
              className="font-medium hover:underline"
            >
              {folder.label}
            </Link>
            <Badge tone={badge.tone}>{badge.text}</Badge>
          </div>
          <span className="text-xs text-muted-foreground">
            {folderSubline(overview, live, folder.id)}
          </span>
        </div>
      </th>
      <td className="border-l border-muted p-2">
        <div
          className="flex h-9 w-full items-center justify-center gap-1.5 rounded-md border border-border bg-muted text-[13px] font-medium"
          title={m.matrix_hub_cell_title({ folder: folder.label })}
        >
          <Database className="size-3.5" aria-hidden="true" />
          {m.matrix_hub_cell()}
        </div>
      </td>
      {devices.map((device) => (
        <MatrixCell
          key={device.id}
          overview={overview}
          live={live}
          folder={folder}
          device={device}
          draft={draft}
          onCycle={() => onCycle(folder.id, device.id)}
          onWhy={() => onWhy(folder.id, device.id)}
        />
      ))}
    </tr>
  );
}
