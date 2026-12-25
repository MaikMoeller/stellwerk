import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Database } from "lucide-react";
import type { Device, Live, Overview } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import {
  type DeviceState,
  deviceSystem,
  type FolderIssue,
  folderIssues,
  issueText,
} from "../lib/device-state";
import { agentOutdated } from "../lib/devices";
import { ago } from "../lib/format";
import { byCount } from "../lib/i18n";
import { deviceFolderCount, deviceSummary, waitingChanges } from "../lib/live";
import { isWaiting } from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { useAgentUpdate } from "./agent-update";
import { DeviceActions } from "./device-actions";
import { DeviceIcon } from "./device-icon";
import { Button } from "./ui/button";
import { Badge, Card } from "./ui/card";
import { ErrorNote } from "./ui/feedback";

// A device as a card: first its state in one word, then its name, its folders with what is
// wrong in them, the small print, and at most one thing to do. The whole card opens the device.

const DOT = {
  neutral: "bg-offline",
  ok: "bg-ok",
  info: "bg-info-accent",
  warn: "bg-warn-foreground",
  danger: "bg-danger",
} as const;

/** The state in one word, colored: the first thing to read. */
export function StateBadge({ state }: { state: DeviceState }) {
  return (
    <Badge tone={state.tone} className="px-2.5 py-0.5 text-xs">
      <span className={cn("size-1.5 rounded-full", DOT[state.tone])} aria-hidden="true" />
      {state.text}
    </Badge>
  );
}

/** The name as the link to the device; `stretch` makes the whole card the link's target. */
export function DeviceName({
  device,
  stretch,
  className,
}: {
  device: Device;
  stretch?: boolean;
  className?: string;
}) {
  return (
    <Link
      to="/devices/$deviceId"
      params={{ deviceId: device.id }}
      className={cn(
        "truncate font-mono font-semibold hover:underline",
        stretch && "after:absolute after:inset-0 after:rounded-xl after:content-['']",
        className,
      )}
    >
      {device.name}
    </Link>
  );
}

/** What the device is doing now, in one line: "Lädt 18 Änderungen · 72 %". */
export function statusLine(overview: Overview, live: Live | undefined, device: Device) {
  return isWaiting(device, overview.revision) && waitingChanges(overview, live, device.id) === 0
    ? m.devices_config_waiting()
    : deviceSummary(overview, live, device);
}

const ISSUE_COLOR = {
  error: "text-danger",
  own: "text-warn-foreground",
  invited: "text-info-foreground dark:text-info-accent",
} as const;

/** "3 Ordner", then only the folders with a problem by name. */
export function FolderSummary({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  const count = deviceFolderCount(overview, device);
  const issues = folderIssues(overview, live, device);
  return (
    <div className="flex flex-col gap-0.5 text-sm">
      <span className="text-muted-foreground">
        {count === 0
          ? m.device_folders_none()
          : byCount(count, m.device_folders_one, () => m.device_folders_other({ count }))}
      </span>
      {issues.map((issue) => (
        <span
          key={issue.folderId}
          className={cn("font-medium break-words", ISSUE_COLOR[issue.kind])}
        >
          {issue.label}: {issueText(issue)}
        </span>
      ))}
    </div>
  );
}

/** "Gerade eben", "vor 3 Tagen", "nie". */
export const lastSeen = (device: Device, now: number) =>
  device.online
    ? m.time_ago_just_now()
    : device.lastSeen === null
      ? m.devices_never()
      : ago(device.lastSeen, now);

/** The agent's version, marked when an update is due. */
export function AgentVersion({ overview, device }: { overview: Overview; device: Device }) {
  if (!device.agentVersion) return null;
  const due = device.approved && agentOutdated(device, overview.version);
  return (
    <span
      className={cn(
        "rounded px-1.5 py-0.5 font-mono text-xs whitespace-nowrap",
        due ? "bg-warn text-warn-foreground" : "bg-muted text-foreground",
      )}
    >
      {due
        ? m.update_versions({ from: device.agentVersion, to: overview.version })
        : m.device_meta_agent({ version: device.agentVersion })}
    </span>
  );
}

/**
 * What there is to do, if anything: unblock, or else look at the folder with a problem and update
 * the agent. Neither hides the other. Above the card's link, so a tap does this and does not open
 * the device.
 */
function CardActions({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  if (!device.approved) return <UnblockAction device={device} />;
  const issue = folderIssues(overview, live, device)[0];
  return (
    <div className="relative z-10 flex flex-wrap items-center gap-2 self-start empty:hidden">
      {issue && <LookAction issue={issue} device={device} />}
      <UpdateAction overview={overview} live={live} device={device} />
    </div>
  );
}

function UnblockAction({ device }: { device: Device }) {
  const queryClient = useQueryClient();
  const unblock = useMutation({
    mutationFn: () => api.updateDevice(device.id, { approved: true }),
    onSuccess: () => refresh(queryClient),
  });
  return (
    <div className="relative z-10 flex flex-wrap items-center gap-2 self-start">
      <Button
        variant="outline"
        size="sm"
        onClick={() => unblock.mutate()}
        disabled={unblock.isPending}
      >
        {m.devices_unblock()}
      </Button>
      <ErrorNote error={unblock.error} />
    </div>
  );
}

/** On a phone the problem can be an open invitation: its folder says which type to pick in the app. */
function LookAction({ issue, device }: { issue: FolderIssue; device: Device }) {
  const text = m.device_action_look({ folder: issue.label });
  return (
    <Button asChild variant="outline" size="sm">
      {issue.kind === "own" ? (
        <Link
          to="/folders/$folderId/devices/$deviceId"
          params={{ folderId: issue.folderId, deviceId: device.id }}
        >
          {text}
        </Link>
      ) : (
        <Link to="/folders/$folderId" params={{ folderId: issue.folderId }}>
          {text}
        </Link>
      )}
    </Button>
  );
}

function UpdateAction({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  const update = useAgentUpdate(overview, live, device);
  if (!update.due || !device.online) return null;
  if (!update.canUpdate) {
    return (
      <Button asChild variant="outline" size="sm">
        <Link to="/devices/$deviceId" params={{ deviceId: device.id }}>
          {m.device_action_update_how()}
        </Link>
      </Button>
    );
  }
  return (
    <>
      <Button variant="outline" size="sm" onClick={update.start} disabled={update.disabled}>
        {m.update_button()}
      </Button>
      <span className="text-xs text-muted-foreground" role="status">
        {update.status()}
      </span>
    </>
  );
}

export function DeviceCard({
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
  const id = `device-${device.id}`;
  return (
    <Card
      aria-labelledby={id}
      className="relative flex h-full flex-col gap-4 bg-background p-5 transition-colors hover:border-border-strong"
    >
      <div className="flex items-start justify-between gap-2">
        <StateBadge state={state} />
        <div className="relative z-10 -mt-2 -mr-2">
          <DeviceActions device={device} />
        </div>
      </div>
      <div className="flex min-w-0 items-center gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-muted">
          <DeviceIcon kind={device.kind} className="size-5" />
        </span>
        <div className="flex min-w-0 flex-col">
          <h2 id={id} className="flex min-w-0 text-lg">
            <DeviceName device={device} stretch />
          </h2>
          <span className="text-[13px] text-muted-foreground">
            {statusLine(overview, live, device)}
          </span>
        </div>
      </div>
      <FolderSummary overview={overview} live={live} device={device} />
      <div className="mt-auto flex flex-col gap-3">
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted-foreground">
          <span>{m.device_seen({ when: lastSeen(device, now) })}</span>
          <span aria-hidden="true">·</span>
          <span>{deviceSystem(device)}</span>
          <AgentVersion overview={overview} device={device} />
        </div>
        <CardActions overview={overview} live={live} device={device} />
      </div>
    </Card>
  );
}

/** The server as the last card: always there, holding every folder. */
export function HubCard({ overview }: { overview: Overview }) {
  return (
    <Card aria-labelledby="device-hub" className="flex h-full flex-col gap-4 bg-subtle p-5">
      <div>
        <StateBadge state={{ tone: "ok", text: m.devices_online(), rank: 1 }} />
      </div>
      <div className="flex min-w-0 items-center gap-3">
        <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-muted">
          <Database className="size-5" aria-hidden="true" />
        </span>
        <h2 id="device-hub" className="font-mono text-lg font-semibold">
          {m.server()}
        </h2>
      </div>
      <span className="text-sm text-muted-foreground">
        {m.devices_hub_holds({ count: overview.folders.length })}
      </span>
      <span className="mt-auto truncate font-mono text-xs text-muted-foreground">
        {overview.hub.address}
      </span>
    </Card>
  );
}
