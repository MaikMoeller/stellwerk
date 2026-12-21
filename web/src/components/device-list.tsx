import { Database } from "lucide-react";
import type { Device, Live, Overview } from "../api/types";
import { type DeviceState, deviceSystem } from "../lib/device-state";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { DeviceActions } from "./device-actions";
import {
  AgentVersion,
  DeviceName,
  FolderSummary,
  lastSeen,
  StateBadge,
  statusLine,
} from "./device-card";
import { DeviceIcon } from "./device-icon";
import { Card } from "./ui/card";

// The devices as rows, with the same parts as the cards but without their action: denser, to
// compare many devices. From a tablet on in columns; on a phone each row stacks, so nothing
// scrolls sideways.

const COLUMNS =
  "md:grid md:grid-cols-[minmax(180px,1.6fr)_minmax(150px,1fr)_minmax(150px,1.4fr)_minmax(110px,0.8fr)_minmax(150px,1fr)_44px] md:items-center md:gap-4";

export function DeviceList({
  overview,
  live,
  devices,
  states,
  now,
}: {
  overview: Overview;
  live: Live | undefined;
  devices: readonly Device[];
  states: ReadonlyMap<string, DeviceState>;
  now: number;
}) {
  return (
    <Card className="overflow-hidden">
      <div
        aria-hidden="true"
        className={cn(
          COLUMNS,
          "hidden border-b border-border bg-subtle px-5 py-2.5 text-xs font-medium text-muted-foreground",
        )}
      >
        <span>{m.devices_column_device()}</span>
        <span>{m.devices_column_status()}</span>
        <span>{m.devices_column_folders()}</span>
        <span>{m.devices_column_seen()}</span>
        <span>{m.devices_column_agent()}</span>
        <span />
      </div>
      <ul aria-label={m.devices_list()}>
        {devices.map((device) => {
          const state = states.get(device.id);
          return (
            state && (
              <DeviceRow
                key={device.id}
                overview={overview}
                live={live}
                device={device}
                state={state}
                now={now}
              />
            )
          );
        })}
        <HubRow overview={overview} />
      </ul>
    </Card>
  );
}

function DeviceRow({
  overview,
  live,
  device,
  state,
  now,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
  state: DeviceState;
  now: number;
}) {
  return (
    <li
      aria-label={device.name}
      className={cn(
        COLUMNS,
        "relative flex flex-col gap-2 border-b border-muted px-5 py-3.5 hover:bg-subtle",
      )}
    >
      <div className="flex min-w-0 items-center gap-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-muted">
          <DeviceIcon kind={device.kind} className="size-[18px]" />
        </span>
        <div className="flex min-w-0 flex-1 flex-col">
          <DeviceName device={device} stretch />
          <span className="text-xs text-muted-foreground">{deviceSystem(device)}</span>
        </div>
        <div className="relative z-10 md:hidden">
          <DeviceActions device={device} />
        </div>
      </div>
      <div className="flex flex-col items-start gap-1">
        <StateBadge state={state} />
        <span className="text-xs text-muted-foreground">{statusLine(overview, live, device)}</span>
      </div>
      <div className="min-w-0">
        <FolderSummary overview={overview} live={live} device={device} />
      </div>
      {/* One line on a phone, two columns from a tablet on. */}
      <div className="flex flex-wrap items-center gap-2 md:contents">
        <span className="text-xs text-muted-foreground md:text-sm md:text-foreground">
          <span className="md:sr-only">{m.devices_column_seen()}: </span>
          {lastSeen(device, now)}
        </span>
        <span>
          <AgentVersion overview={overview} device={device} />
        </span>
      </div>
      <div className="relative z-10 hidden md:block">
        <DeviceActions device={device} />
      </div>
    </li>
  );
}

function HubRow({ overview }: { overview: Overview }) {
  return (
    <li
      aria-label={m.server()}
      className={cn(COLUMNS, "flex flex-col gap-2 bg-subtle px-5 py-3.5")}
    >
      <div className="flex min-w-0 items-center gap-3">
        <span className="grid size-9 shrink-0 place-items-center rounded-lg bg-muted">
          <Database className="size-[18px]" aria-hidden="true" />
        </span>
        <div className="flex min-w-0 flex-col">
          <span className="font-mono font-semibold">{m.server()}</span>
          <span className="truncate text-xs text-muted-foreground">{overview.hub.address}</span>
        </div>
      </div>
      <div>
        <StateBadge state={{ tone: "ok", text: m.devices_online(), rank: 1 }} />
      </div>
      <span className="text-sm text-muted-foreground">
        {m.devices_hub_holds({ count: overview.folders.length })}
      </span>
    </li>
  );
}
