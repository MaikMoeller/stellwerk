import { Link } from "@tanstack/react-router";
import { Database } from "lucide-react";
import type { Device, Folder, Live, Overview } from "../api/types";
import type { Row } from "../lib/draft-store";
import { deviceStatus, nowSeconds } from "../lib/format";
import {
  failureText,
  folderSize,
  hubMissingText,
  shareStatus,
  syncProgress,
  unknownText,
} from "../lib/live";
import { type CellMode, matrixDevices } from "../lib/matrix";
import { defaultPath } from "../lib/paths";
import { appFolderType } from "../lib/phones";
import { failure, hubMissing } from "../lib/progress";
import { cn } from "../lib/utils";
import { hasReason } from "../lib/why";
import { m } from "../paraglide/messages.js";
import { StatusDot } from "./device-icon";
import { PathField } from "./path-field";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { DoneNote, ErrorNote } from "./ui/feedback";
import { Input } from "./ui/input";
import { Select } from "./ui/select";
import { useFolderRows } from "./use-folder-rows";

const options = (): { value: CellMode; label: string }[] => [
  { value: "sendReceive", label: m.folder_option_both() },
  { value: "sendOnly", label: m.mode_legend_send() },
  { value: "receiveOnly", label: m.mode_legend_receive() },
  { value: "off", label: m.mode_off() },
];

/**
 * Device, mode, path, status: the same columns for the header and every row once the card is
 * wide enough (a container query, so the sidebar counts); narrower, each row stacks.
 */
const GRID =
  "grid grid-cols-1 gap-2 border-b px-5 py-3 @3xl:grid-cols-[minmax(160px,1fr)_220px_minmax(240px,2fr)_minmax(160px,1fr)] @3xl:gap-3";

/** Mode and path of a folder per device. */
export function FolderDevices({
  overview,
  live,
  folder,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
}) {
  const devices = matrixDevices(overview);
  const now = nowSeconds();
  const rows = useFolderRows(overview, folder, devices);

  return (
    <Card aria-label={m.folder_devices_label()} className="@container overflow-hidden">
      <div>
        <div
          className={cn(
            GRID,
            "hidden border-border bg-subtle text-xs font-medium text-muted-foreground @3xl:grid",
          )}
        >
          <div>{m.folder_column_device()}</div>
          <div>{m.folder_column_mode()}</div>
          <div>{m.folder_column_path()}</div>
          <div>{m.folder_column_status()}</div>
        </div>
        <HubRow folder={folder} live={live} />
        {devices.map((device) => (
          <DeviceRow
            key={device.id}
            device={device}
            row={rows.shown(device.id)}
            onChange={(row) => rows.set(device.id, row)}
            status={shareStatus(device, live, folder.id, overview.revision)}
            files={explainable(live, folder.id, device) ? folder : undefined}
            placeholder={defaultPath(folder.label)}
            now={now}
          />
        ))}
        {devices.length === 0 && (
          <p className="px-5 py-6 text-muted-foreground">{m.folder_no_devices()}</p>
        )}
      </div>
      <div className="flex flex-wrap items-center justify-between gap-3 bg-subtle px-5 py-3 text-xs text-muted-foreground">
        <span>{m.folder_new_path_hint()}</span>
        <div className="flex items-center gap-3">
          <ErrorNote error={rows.error} className="text-xs" />
          <DoneNote text={rows.done} className="text-xs" />
          {rows.changed && (
            <Button variant="outline" size="sm" onClick={rows.discard}>
              {m.matrix_discard()}
            </Button>
          )}
          <Button size="sm" disabled={!rows.changed || rows.sending} onClick={rows.save}>
            {m.save()}
          </Button>
        </div>
      </div>
    </Card>
  );
}

/** A device that is below 100 % or keeps changes of its own: its files can be shown. */
function explainable(live: Live | undefined, folderId: string, device: Device): boolean {
  const done = syncProgress(live, folderId, device.id);
  return done !== undefined && hasReason(done.percent, done.localChanges);
}

/** The hub's own copy: complete, or what is wrong with it. */
function hubStatus(live: Live | undefined, folderId: string): string {
  const hub = live?.hub.folders[folderId];
  if (!hub) return unknownText(live);
  const failed = failure(hub);
  if (failed) return m.share_error({ error: failureText(failed) });
  const missing = hubMissing(hub);
  return missing > 0 ? hubMissingText(missing) : m.folder_hub_copy();
}

function HubRow({ folder, live }: { folder: Folder; live: Live | undefined }) {
  const size = folderSize(live, folder.id);
  return (
    <div className={cn(GRID, "items-center border-muted")}>
      <div className="flex flex-col">
        <span className="inline-flex items-center gap-1.5 font-mono font-medium">
          <Database className="size-3.5" aria-hidden="true" />
          {m.server()}
        </span>
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <StatusDot online /> {m.devices_online()}
        </span>
      </div>
      <Select
        disabled
        aria-label={m.folder_mode_for({ device: m.server() })}
        value="hub"
        onValueChange={() => undefined}
        options={[{ value: "hub", label: m.folder_hub_mode() }]}
      />
      <Input
        disabled
        aria-label={m.folder_path_for({ device: m.server() })}
        value={`folders/${folder.syncthingFolderId}`}
      />
      <span className="text-[13px] text-muted-foreground">
        {hubStatus(live, folder.id)}
        {size ? ` · ${size}` : ""}
      </span>
    </div>
  );
}

function DeviceRow({
  device,
  row,
  onChange,
  status,
  files,
  placeholder,
  now,
}: {
  device: Device;
  row: Row;
  onChange: (row: Partial<Row>) => void;
  status: string;
  /** The folder whose files are not in sync on the device, to link to them. */
  files: Folder | undefined;
  placeholder: string;
  now: number;
}) {
  const off = row.mode === "off";
  return (
    <div className={cn(GRID, "items-center border-muted")}>
      <div className="flex min-w-0 flex-col">
        <span className="truncate font-mono font-medium">{device.name}</span>
        <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <StatusDot online={device.online} /> {deviceStatus(device, now)}
        </span>
      </div>
      <Select
        aria-label={m.folder_mode_for({ device: device.name })}
        value={row.mode}
        onValueChange={(mode) => onChange({ mode })}
        options={options()}
      />
      {device.managed ? (
        <PathField
          device={device}
          label={m.folder_path_for({ device: device.name })}
          value={off ? "" : row.path}
          placeholder={off ? m.folder_not_here() : placeholder}
          disabled={off}
          onChange={(path) => onChange({ path })}
        />
      ) : (
        // The phone picks the path when it accepts the invitation; Stellwerk never sees it.
        <Input
          disabled
          aria-label={m.folder_path_for({ device: device.name })}
          value=""
          placeholder={off ? m.folder_not_here() : m.phone_path_in_app()}
        />
      )}
      <span className="flex flex-wrap items-baseline gap-x-2 text-[13px] text-muted-foreground">
        {off ? m.folder_not_here() : status}
        {row.mode !== "off" && !device.managed && (
          <span className="w-full">{appFolderType(row.mode)}</span>
        )}
        {!off && files && (
          <Link
            to="/folders/$folderId/devices/$deviceId"
            params={{ folderId: files.id, deviceId: device.id }}
            aria-label={m.files_open({ folder: files.label, device: device.name })}
            className="inline-flex items-center font-medium text-foreground underline underline-offset-2 hover:no-underline pointer-coarse:min-h-11"
          >
            {m.files_link()}
          </Link>
        )}
      </span>
    </div>
  );
}
