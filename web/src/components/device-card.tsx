import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Database } from "lucide-react";
import type { ReactNode } from "react";
import type { Device, Live, Overview } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { type DeviceState, type FolderIssue, folderIssues, issueText } from "../lib/device-state";
import { agentOutdated } from "../lib/devices";
import { ago, osLabel } from "../lib/format";
import { byCount } from "../lib/i18n";
import { deviceFolderCount, deviceSummary, waitingChanges } from "../lib/live";
import { isWaiting } from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { useAgentUpdate } from "./agent-update";
import { DeviceActions } from "./device-actions";
import { DeviceIcon } from "./device-icon";
import { Badge, Card } from "./ui/card";
import { ErrorNote } from "./ui/feedback";

// A device as a card: its name and state on top, then the same lines in the same order on every
// card, each with its label. A line is as high on every card of a row (subgrid), so the eye finds
// the same thing at the same place. What there is to do stands in the line it is about. The whole
// card opens the device. Spielstand's device cards are built the same way.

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

const STATE_COLOR = {
  neutral: "text-muted-strong",
  ok: "text-ok-foreground",
  info: "text-info-foreground dark:text-info-accent",
  warn: "text-warn-foreground",
  danger: "text-danger",
} as const;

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

/** One line of a card: its label, then what it says. */
function Line({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid min-h-9 grid-cols-[4.5rem_minmax(0,1fr)] items-baseline gap-3 border-t border-border py-2 pointer-coarse:min-h-11 pointer-coarse:py-3">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="flex min-w-0 flex-wrap items-baseline justify-between gap-x-3 gap-y-1 text-[13px] leading-5 pointer-coarse:gap-y-7">
        {children}
      </dd>
    </div>
  );
}

/**
 * Above the card's link, so a tap does this and does not open the device. For a finger 44 px high,
 * reaching into the gap of the line (`Line`), which is wide enough for two of them.
 */
const ACTION =
  "relative z-10 cursor-pointer font-medium text-info-foreground underline-offset-4 hover:underline disabled:cursor-default disabled:text-muted-foreground disabled:no-underline pointer-coarse:-my-3 pointer-coarse:py-3 dark:text-info-accent";

function UnblockAction({ device }: { device: Device }) {
  const queryClient = useQueryClient();
  const unblock = useMutation({
    mutationFn: () => api.updateDevice(device.id, { approved: true }),
    onSuccess: () => refresh(queryClient),
  });
  return (
    <>
      <button
        type="button"
        className={ACTION}
        onClick={() => unblock.mutate()}
        disabled={unblock.isPending}
      >
        {m.devices_unblock()}
      </button>
      <ErrorNote error={unblock.error} className="basis-full" />
    </>
  );
}

/** On a phone the problem can be an open invitation: its folder says which type to pick in the app. */
function IssueLink({ issue, device }: { issue: FolderIssue; device: Device }) {
  const text = `${issue.label}: ${issueText(issue)}`;
  const className = cn(ACTION, "min-w-0 break-words");
  return issue.kind === "own" ? (
    <Link
      to="/folders/$folderId/devices/$deviceId"
      params={{ folderId: issue.folderId, deviceId: device.id }}
      className={className}
    >
      {text}
    </Link>
  ) : (
    <Link to="/folders/$folderId" params={{ folderId: issue.folderId }} className={className}>
      {text}
    </Link>
  );
}

/** The agent's version; when a newer one is due, both and the way to get it. */
function AgentFact({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  const update = useAgentUpdate(overview, live, device);
  if (!device.managed) return m.device_agent_none();
  if (!update.due)
    return <span className="font-mono text-xs leading-5">{device.agentVersion || "–"}</span>;
  return (
    <>
      <span className="font-mono text-xs leading-5 whitespace-nowrap text-warn-foreground">
        {device.agentVersion} → {overview.version}
      </span>
      {device.online &&
        (update.canUpdate ? (
          <button
            type="button"
            className={ACTION}
            onClick={update.start}
            disabled={update.disabled}
            title={m.update_hint()}
          >
            {m.update_button()}
          </button>
        ) : (
          <Link to="/devices/$deviceId" params={{ deviceId: device.id }} className={ACTION}>
            {m.device_action_update_how()}
          </Link>
        ))}
      <span className="basis-full text-xs text-muted-foreground empty:sr-only" role="status">
        {update.started && update.status()}
      </span>
    </>
  );
}

/** Six rows of the grid around it: the head and five lines, each as high as on its neighbours. */
const CARD = "row-span-6 grid grid-rows-subgrid gap-0 px-5 pt-5 pb-3";
const LINES = "row-span-5 grid grid-rows-subgrid gap-0";

/** Icon, name and state; what can be done with the device at the top right. */
function CardHead({
  icon,
  state,
  children,
  actions,
}: {
  icon: ReactNode;
  state: DeviceState;
  children: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="flex min-w-0 flex-wrap items-start gap-x-3 gap-y-1 pb-4">
      <span className="grid size-10 shrink-0 place-items-center rounded-lg bg-muted">{icon}</span>
      <div className="flex min-w-0 flex-1 flex-col">
        {children}
        <span
          className={cn(
            "flex items-center gap-1.5 text-[13px] font-medium",
            STATE_COLOR[state.tone],
          )}
        >
          <span
            className={cn("size-1.5 shrink-0 rounded-full", DOT[state.tone])}
            aria-hidden="true"
          />
          {state.text}
        </span>
      </div>
      {actions}
    </div>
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
      className={cn(CARD, "relative bg-background transition-colors hover:border-border-strong")}
    >
      <CardHead
        icon={<DeviceIcon kind={device.kind} className="size-5" />}
        state={state}
        actions={<DeviceActions device={device} inCard />}
      >
        <h2 id={id} className="flex min-w-0 text-base leading-6">
          <DeviceName device={device} stretch />
        </h2>
      </CardHead>
      <dl className={LINES}>
        <Line label={m.device_line_now()}>
          {statusLine(overview, live, device)}
          {!device.approved && <UnblockAction device={device} />}
        </Line>
        <Line label={m.devices_column_folders()}>
          {deviceFolderCount(overview, device)}
          {folderIssues(overview, live, device).map((issue) => (
            <IssueLink key={issue.folderId} issue={issue} device={device} />
          ))}
        </Line>
        <Line label={m.devices_column_agent()}>
          <AgentFact overview={overview} live={live} device={device} />
        </Line>
        <Line label={m.device_line_seen()}>{lastSeen(device, now)}</Line>
        <Line label={m.device_line_system()}>
          {device.managed ? osLabel(device.os) : m.device_system_phone()}
        </Line>
      </dl>
    </Card>
  );
}

/** The server as the last card: always there, holding every folder. */
export function HubCard({ overview }: { overview: Overview }) {
  return (
    <Card aria-labelledby="device-hub" className={cn(CARD, "bg-subtle")}>
      <CardHead
        icon={<Database className="size-5" aria-hidden="true" />}
        state={{ tone: "ok", text: m.devices_online(), rank: 1 }}
      >
        <h2 id="device-hub" className="font-mono text-base leading-6 font-semibold">
          {m.server()}
        </h2>
      </CardHead>
      <dl className={LINES}>
        <Line label={m.device_line_now()}>{m.device_hub_role()}</Line>
        <Line label={m.devices_column_folders()}>{overview.folders.length}</Line>
        <Line label={m.device_line_version()}>
          <span className="font-mono text-xs leading-5">{overview.version}</span>
        </Line>
        <Line label={m.device_line_address()}>
          <span className="min-w-0 font-mono text-xs leading-5 break-all">
            {overview.hub.address}
          </span>
        </Line>
      </dl>
    </Card>
  );
}
