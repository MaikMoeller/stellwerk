import { Link } from "@tanstack/react-router";
import { Clock, Database, Smartphone } from "lucide-react";
import { memo, useState } from "react";
import type { Device, DeviceKind, Folder, Overview } from "../api/types";
import { type Cell, explainable, matrixRow } from "../lib/cell";
import { deviceStatus, nowSeconds } from "../lib/format";
import { byCount } from "../lib/i18n";
import { type CellMode, type Draft, draftOf, MODES, modeLabel } from "../lib/matrix";
import { appFolderType } from "../lib/phones";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { DeviceIcon, StatusDot } from "./device-icon";
import { ModeIcon } from "./mode-menu";
import { Badge } from "./ui/card";
import { Select } from "./ui/select";
import { useLive } from "./use-live";

// The matrix on a phone: one block per folder, its devices as a list, the mode picked from a
// list. Devices without the folder are folded, or the page would be as long as folders × devices.

const MODE_OPTIONS = () =>
  MODES.map((mode) => ({
    value: mode,
    label: (
      <span className="inline-flex items-center gap-2">
        <ModeIcon mode={mode} />
        {modeLabel(mode)}
      </span>
    ),
  }));

/** Whether the device has the folder, or gets it with the draft. */
const holds = (cell: Cell) => cell.mode !== "off" || cell.changed;

export function MatrixCards({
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
  return (
    <ul aria-label={m.matrix_label()} className="flex flex-col">
      {folders.map((folder) => (
        <FolderBlock
          key={folder.id}
          overview={overview}
          folder={folder}
          devices={devices}
          draft={draftOf(draft, folder.id)}
          onSet={onSet}
        />
      ))}
    </ul>
  );
}

/** Reads the live state itself, as the rows of the table do. */
const FolderBlock = memo(function FolderBlock({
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
  const { row, seen } = useLive((live) => ({
    row: matrixRow(overview, live, draft, folder, devices),
    seen: devices.map((device) => deviceStatus(device, nowSeconds())),
  }));
  const { id, label, badge, subline, cells } = row;
  const [all, setAll] = useState(false);
  const without = cells.filter((cell) => !holds(cell)).length;
  const lines = devices.flatMap((device, i) => {
    const cell = cells[i];
    return cell && (all || holds(cell)) ? [{ device, cell, seen: seen[i] ?? "" }] : [];
  });
  return (
    <li aria-label={label} className="flex flex-col border-b border-border px-4 py-4">
      <div className="flex flex-wrap items-center gap-2">
        <Link
          to="/folders/$folderId"
          params={{ folderId: id }}
          className="py-1 text-base font-semibold hover:underline"
        >
          {label}
        </Link>
        <Badge tone={badge.tone}>{badge.text}</Badge>
      </div>
      <span className="text-xs text-muted-foreground">{subline}</span>
      <ul className="mt-2 flex flex-col">
        <li className="flex min-h-12 items-center gap-3 border-b border-muted py-1.5 text-sm">
          <Database className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span className="font-mono font-medium">{m.server()}</span>
          <span className="ml-auto text-xs text-muted-foreground">{m.matrix_hub_cell()}</span>
        </li>
        {lines.map(({ device, cell, seen }) => (
          <DeviceLine
            key={device.id}
            folderId={id}
            folder={label}
            cell={cell}
            kind={device.kind}
            online={device.online}
            seen={seen}
            onSet={onSet}
          />
        ))}
      </ul>
      {without > 0 && (
        <button
          type="button"
          aria-expanded={all}
          onClick={() => setAll(!all)}
          className="min-h-11 cursor-pointer self-start text-xs font-medium underline underline-offset-2"
        >
          {all
            ? m.matrix_without_hide()
            : byCount(without, m.matrix_without_one, () =>
                m.matrix_without_other({ count: without }),
              )}
        </button>
      )}
    </li>
  );
});

type LineProps = {
  folderId: string;
  folder: string;
  cell: Cell;
  kind: DeviceKind;
  online: boolean;
  /** "Online", "Offline · 3 days". */
  seen: string;
  onSet: (folderId: string, deviceId: string, mode: CellMode) => void;
};

const DeviceLine = memo(function DeviceLine(props: LineProps) {
  const { folderId, folder, cell, kind, online, seen, onSet } = props;
  const { deviceId, device } = cell;
  return (
    <li className="flex items-center gap-3 border-b border-muted py-1.5 last:border-b-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="flex items-center gap-1.5 font-medium">
          <DeviceIcon kind={kind} className="size-3.5 shrink-0" />
          <span className="truncate font-mono text-[13px]">{device}</span>
        </span>
        <span className="flex flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
          <StatusDot online={online} />
          {seen}
          {cell.waiting && (
            <span className="inline-flex items-center gap-0.5 text-info-foreground dark:text-info-accent">
              <Clock className="size-3" aria-hidden="true" />
              {m.matrix_waiting()}
            </span>
          )}
          {cell.setup && <span>{m.matrix_setup()}</span>}
          {cell.invited && (
            <span className="inline-flex items-center gap-0.5 text-info-foreground dark:text-info-accent">
              <Smartphone className="size-3" aria-hidden="true" />
              {m.matrix_invited()}
            </span>
          )}
        </span>
        {/* On a phone the mode is what to set in the app; Stellwerk can't set it there. */}
        {!cell.managed && cell.mode !== "off" && (
          <span className="text-xs text-muted-foreground">{appFolderType(cell.mode)}</span>
        )}
        {explainable(cell) && (
          // Short on screen ("72 % – Dateien ansehen"); the name says which folder and device.
          <Link
            to="/folders/$folderId/devices/$deviceId"
            params={{ folderId, deviceId }}
            aria-label={m.files_open_badge({
              badge: cell.badge ?? "",
              folder,
              device,
            })}
            className={cn(
              "-ml-1 inline-flex min-h-11 items-center self-start px-1 text-xs font-medium underline underline-offset-2",
              cell.keeps ? "text-warn-foreground" : "text-info-foreground dark:text-info-accent",
            )}
          >
            {cell.badge} – {m.files_link()}
          </Link>
        )}
      </div>
      <Select
        aria-label={m.matrix_mode_for({ folder, device })}
        value={cell.mode}
        onValueChange={(mode) => onSet(folderId, deviceId, mode)}
        options={MODE_OPTIONS()}
        className={cn(
          "w-[156px] shrink-0",
          cell.changed && "ring-2 ring-info-accent ring-offset-2 ring-offset-background",
        )}
      />
    </li>
  );
});
