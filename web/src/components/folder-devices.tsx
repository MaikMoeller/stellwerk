import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";
import type { Device, DeviceKind, Folder, Live, Overview } from "../api/types";
import type { Row } from "../lib/draft-store";
import { deviceStatus, nowSeconds } from "../lib/format";
import {
  deviceFailure,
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
import { DeviceIcon } from "./device-icon";
import { PathField } from "./path-field";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { DoneNote, ErrorNote } from "./ui/feedback";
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
  "grid grid-cols-1 gap-2 border-b px-5 py-3 @3xl:grid-cols-[minmax(150px,1fr)_190px_minmax(210px,1.6fr)_minmax(180px,1.4fr)] @3xl:gap-4";

/** As high as two lines of text, so one with less to say is no lower than its neighbours. */
const ROW = "items-center border-border @3xl:min-h-17";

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
          <div className="px-3">{m.folder_column_mode()}</div>
          <div className="px-3">{m.folder_column_path()}</div>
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
            failed={deviceFailure(live, folder.id, device) !== undefined}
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

/** Who the row is about, as on the device cards: icon, name, state below. */
function DeviceFact({
  kind,
  name,
  online,
  text,
}: {
  kind: DeviceKind;
  name: string;
  online: boolean;
  text: string;
}) {
  return (
    <div className="flex min-w-0 items-center gap-3">
      <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-muted">
        <DeviceIcon kind={kind} className="size-4" />
      </span>
      <div className="flex min-w-0 flex-col">
        <span className="truncate font-mono font-medium">{name}</span>
        <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
          <span
            className={cn("size-1.5 shrink-0 rounded-full", online ? "bg-ok" : "bg-offline")}
            aria-hidden="true"
          />
          {text}
        </span>
      </div>
    </div>
  );
}

/** What cannot be changed here: plain text where the others have a field, starting level with it. */
function Fixed({
  label,
  children,
  className,
}: {
  /** What it is, read out where a field would have a label. */
  label?: string;
  children: ReactNode;
  className?: string;
}) {
  return (
    <span className={cn("min-w-0 text-sm text-muted-foreground @3xl:px-3", className)}>
      {label && <span className="sr-only">{label}: </span>}
      {children}
    </span>
  );
}

/** The state, and below it what belongs to it; two short lines keep the rows equally high. */
function Status({
  text,
  failed,
  children,
}: {
  text: string;
  failed?: boolean;
  children?: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-col text-[13px] leading-5">
      <span className={failed ? "text-danger" : undefined}>{text}</span>
      {children}
    </div>
  );
}

function HubRow({ folder, live }: { folder: Folder; live: Live | undefined }) {
  const size = folderSize(live, folder.id);
  const hub = live?.hub.folders[folder.id];
  return (
    <div className={cn(GRID, ROW)}>
      <DeviceFact kind="server" name={m.server()} online text={m.devices_online()} />
      <Fixed label={m.folder_mode_for({ device: m.server() })}>{m.folder_hub_mode()}</Fixed>
      <Fixed
        label={m.folder_path_for({ device: m.server() })}
        className="font-mono break-all"
      >{`folders/${folder.syncthingFolderId}`}</Fixed>
      <Status text={hubStatus(live, folder.id)} failed={hub && failure(hub) !== undefined}>
        {size && <span className="text-xs leading-5 text-muted-foreground">{size}</span>}
      </Status>
    </div>
  );
}

function DeviceRow({
  device,
  row,
  onChange,
  status,
  failed,
  files,
  placeholder,
  now,
}: {
  device: Device;
  row: Row;
  onChange: (row: Partial<Row>) => void;
  status: string;
  failed: boolean;
  /** The folder whose files are not in sync on the device, to link to them. */
  files: Folder | undefined;
  placeholder: string;
  now: number;
}) {
  const off = row.mode === "off";
  return (
    <div className={cn(GRID, ROW)}>
      <DeviceFact
        kind={device.kind}
        name={device.name}
        online={device.online}
        text={deviceStatus(device, now)}
      />
      <Select
        aria-label={m.folder_mode_for({ device: device.name })}
        value={row.mode}
        onValueChange={(mode) => onChange({ mode })}
        options={options()}
      />
      {off && <Fixed>{m.folder_not_here()}</Fixed>}
      {!off && device.managed && (
        <PathField
          device={device}
          label={m.folder_path_for({ device: device.name })}
          value={row.path}
          placeholder={placeholder}
          onChange={(path) => onChange({ path })}
        />
      )}
      {/* The phone picks the path when it accepts the invitation; Stellwerk never sees it. */}
      {!off && !device.managed && <Fixed>{m.phone_path_in_app()}</Fixed>}
      {!off && (
        <Status text={status} failed={failed}>
          {row.mode !== "off" && !device.managed && (
            <span className="text-xs leading-5 text-muted-foreground">
              {appFolderType(row.mode)}
            </span>
          )}
          {files && (
            <Link
              to="/folders/$folderId/devices/$deviceId"
              params={{ folderId: files.id, deviceId: device.id }}
              aria-label={m.files_open({ folder: files.label, device: device.name })}
              className="inline-flex items-center self-start font-medium text-info-foreground underline-offset-4 hover:underline pointer-coarse:min-h-11 dark:text-info-accent"
            >
              {m.files_link()}
            </Link>
          )}
        </Status>
      )}
    </div>
  );
}
