import { Link } from "@tanstack/react-router";
import { Clock, Database, Smartphone } from "lucide-react";
import { useState } from "react";
import type { Device, Folder, Live, Overview } from "../api/types";
import { cellState, explainable } from "../lib/cell";
import { deviceStatus, nowSeconds } from "../lib/format";
import { byCount } from "../lib/i18n";
import { folderBadge, folderSubline } from "../lib/live";
import { type CellMode, cellMode, type Draft, MODES, modeLabel, storedMode } from "../lib/matrix";
import { appFolderType } from "../lib/phones";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { DeviceIcon, StatusDot } from "./device-icon";
import { ModeIcon } from "./matrix-cell";
import { Badge } from "./ui/card";
import { Select } from "./ui/select";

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

export function MatrixCards({
  overview,
  live,
  folders,
  devices,
  draft,
  onSet,
}: {
  overview: Overview;
  live: Live | undefined;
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
          live={live}
          folder={folder}
          devices={devices}
          draft={draft}
          onSet={(deviceId, mode) => onSet(folder.id, deviceId, mode)}
        />
      ))}
    </ul>
  );
}

function FolderBlock({
  overview,
  live,
  folder,
  devices,
  draft,
  onSet,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
  devices: readonly Device[];
  draft: Draft;
  onSet: (deviceId: string, mode: CellMode) => void;
}) {
  const badge = folderBadge(overview, live, folder.id);
  const now = nowSeconds();
  const [all, setAll] = useState(false);
  const holds = (device: Device) =>
    storedMode(overview, folder.id, device.id) !== "off" ||
    cellMode(overview, draft, folder.id, device.id) !== "off";
  const without = devices.filter((device) => !holds(device));
  return (
    <li aria-label={folder.label} className="flex flex-col border-b border-border px-4 py-4">
      <div className="flex flex-wrap items-center gap-2">
        <Link
          to="/folders/$folderId"
          params={{ folderId: folder.id }}
          className="py-1 text-base font-semibold hover:underline"
        >
          {folder.label}
        </Link>
        <Badge tone={badge.tone}>{badge.text}</Badge>
      </div>
      <span className="text-xs text-muted-foreground">
        {folderSubline(overview, live, folder.id)}
      </span>
      <ul className="mt-2 flex flex-col">
        <li className="flex min-h-12 items-center gap-3 border-b border-muted py-1.5 text-sm">
          <Database className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
          <span className="font-mono font-medium">{m.server()}</span>
          <span className="ml-auto text-xs text-muted-foreground">{m.matrix_hub_cell()}</span>
        </li>
        {(all ? devices : devices.filter(holds)).map((device) => (
          <DeviceLine
            key={device.id}
            overview={overview}
            live={live}
            folder={folder}
            device={device}
            draft={draft}
            now={now}
            onSet={(mode) => onSet(device.id, mode)}
          />
        ))}
      </ul>
      {without.length > 0 && (
        <button
          type="button"
          aria-expanded={all}
          onClick={() => setAll(!all)}
          className="min-h-11 cursor-pointer self-start text-xs font-medium underline underline-offset-2"
        >
          {all
            ? m.matrix_without_hide()
            : byCount(without.length, m.matrix_without_one, () =>
                m.matrix_without_other({ count: without.length }),
              )}
        </button>
      )}
    </li>
  );
}

function DeviceLine({
  overview,
  live,
  folder,
  device,
  draft,
  now,
  onSet,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
  device: Device;
  draft: Draft;
  now: number;
  onSet: (mode: CellMode) => void;
}) {
  const state = cellState(overview, live, draft, folder, device);
  return (
    <li className="flex items-center gap-3 border-b border-muted py-1.5 last:border-b-0">
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="flex items-center gap-1.5 font-medium">
          <DeviceIcon kind={device.kind} className="size-3.5 shrink-0" />
          <span className="truncate font-mono text-[13px]">{device.name}</span>
        </span>
        <span className="flex flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
          <StatusDot online={device.online} />
          {deviceStatus(device, now)}
          {state.waiting && (
            <span className="inline-flex items-center gap-0.5 text-info-foreground dark:text-info-accent">
              <Clock className="size-3" aria-hidden="true" />
              {m.matrix_waiting()}
            </span>
          )}
          {state.invited && (
            <span className="inline-flex items-center gap-0.5 text-info-foreground dark:text-info-accent">
              <Smartphone className="size-3" aria-hidden="true" />
              {m.matrix_invited()}
            </span>
          )}
        </span>
        {/* On a phone the mode is what to set in the app; Stellwerk can't set it there. */}
        {!device.managed && state.mode !== "off" && (
          <span className="text-xs text-muted-foreground">{appFolderType(state.mode)}</span>
        )}
        {explainable(state) && (
          // Short on screen ("72 % – Dateien ansehen"); the name says which folder and device.
          <Link
            to="/folders/$folderId/devices/$deviceId"
            params={{ folderId: folder.id, deviceId: device.id }}
            aria-label={m.files_open_badge({
              badge: state.badge ?? "",
              folder: folder.label,
              device: device.name,
            })}
            className={cn(
              "-ml-1 inline-flex min-h-11 items-center self-start px-1 text-xs font-medium underline underline-offset-2",
              state.keeps ? "text-warn-foreground" : "text-info-foreground dark:text-info-accent",
            )}
          >
            {state.badge} – {m.files_link()}
          </Link>
        )}
      </div>
      <Select
        aria-label={m.matrix_mode_for({ folder: folder.label, device: device.name })}
        value={state.mode}
        onValueChange={onSet}
        options={MODE_OPTIONS()}
        className={cn(
          "w-[156px] shrink-0",
          state.changed && "ring-2 ring-info-accent ring-offset-2 ring-offset-background",
        )}
      />
    </li>
  );
}
