import { Link } from "@tanstack/react-router";
import {
  Check,
  ChevronRight,
  CircleDot,
  EyeOff,
  HardDrive,
  MonitorUp,
  Radar,
  Smartphone,
  TriangleAlert,
  Unplug,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import type { Device } from "../api/types";
import { byCount } from "../lib/i18n";
import { formatBytes, formatCount } from "../lib/live";
import { type Need, needKey, urgent } from "../lib/needs";
import { loadNeedsOpen, saveNeedsOpen } from "../lib/needs-open";
import { withHint } from "../lib/problem";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Badge, Card } from "./ui/card";

/** What to do when Syncthing cannot watch a folder. */
const UNWATCHED_HELP = "https://speicherstadt.org/stellwerk/troubleshooting.html#unwatched";

/** The warning colour sits on the button only; the row itself stays calm. */
const actionClass = "border-warn-border bg-warn text-warn-foreground hover:bg-warn/70";

function Row({ icon, text, action }: { icon: ReactNode; text: ReactNode; action: ReactNode }) {
  return (
    <li className="flex flex-wrap items-center gap-3 border-t border-border py-3 first:border-0">
      <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-muted-foreground">
        {icon}
      </span>
      <p className="min-w-48 flex-1 text-sm break-words">{text}</p>
      <Button variant="outline" size="sm" className={actionClass} asChild>
        {action}
      </Button>
    </li>
  );
}

function updatesText(devices: Device[], zentrale: string): string {
  const [only] = devices;
  if (devices.length === 1 && only) {
    return m.needs_update({ device: only.name, from: only.agentVersion, to: zentrale });
  }
  const names = devices.map((d) => d.name).join(", ");
  return m.needs_updates({ count: devices.length, devices: names, to: zentrale });
}

/** An error in a folder, or that Syncthing cannot watch it. */
function FolderProblem({ need }: { need: Extract<Need, { kind: "error" | "unwatched" }> }) {
  const { message } = need;
  const said = { folder: need.folder.label, device: need.device, message };
  if (need.kind === "error") {
    return (
      <Row
        icon={<TriangleAlert className="size-4" aria-hidden="true" />}
        text={m.needs_error({ ...said, message: withHint(message) })}
        action={
          <Link to="/folders/$folderId" params={{ folderId: need.folder.id }}>
            {m.needs_error_action()}
          </Link>
        }
      />
    );
  }
  // Without a hint: the usual ones are about writing files, and „no space left“ means something
  // else here, the limit of inotify. The link says what helps.
  return (
    <Row
      icon={<EyeOff className="size-4" aria-hidden="true" />}
      text={m.needs_unwatched(said)}
      action={
        <a href={UNWATCHED_HELP} target="_blank" rel="noreferrer">
          {m.needs_unwatched_action()}
        </a>
      }
    />
  );
}

function DeviceProblem({ need }: { need: Extract<Need, { kind: "device" }> }) {
  return (
    <Row
      icon={<TriangleAlert className="size-4" aria-hidden="true" />}
      text={m.needs_device({ device: need.device.name, message: withHint(need.message) })}
      action={
        <Link to="/devices/$deviceId" params={{ deviceId: need.device.id }}>
          {m.needs_device_action()}
        </Link>
      }
    />
  );
}

function Conflicts({ need }: { need: Extract<Need, { kind: "conflict" }> }) {
  return (
    <Row
      icon={<TriangleAlert className="size-4" aria-hidden="true" />}
      text={byCount(
        need.files.length,
        () => m.needs_conflict({ folder: need.folder.label, file: need.files[0] ?? "" }),
        () =>
          m.needs_conflicts({
            folder: need.folder.label,
            count: formatCount(need.files.length),
          }),
      )}
      action={
        <Link
          to="/folders/$folderId"
          params={{ folderId: need.folder.id }}
          search={{ tab: "conflicts" }}
        >
          {m.needs_conflict_action()}
        </Link>
      }
    />
  );
}

function NeedRow({ need, zentrale }: { need: Need; zentrale: string }) {
  switch (need.kind) {
    case "space":
      return (
        <Row
          icon={<HardDrive className="size-4" aria-hidden="true" />}
          text={m.needs_space({ size: formatBytes(need.freeBytes) })}
          action={<Link to="/folders">{m.needs_space_action()}</Link>}
        />
      );
    case "conflict":
      return <Conflicts need={need} />;
    case "waiting":
      return (
        <Row
          icon={<Radar className="size-4" aria-hidden="true" />}
          text={m.needs_waiting({
            device: need.device.name,
            fingerprint: need.device.fingerprint,
          })}
          action={<Link to="/devices">{m.needs_waiting_action()}</Link>}
        />
      );
    case "device":
      return <DeviceProblem need={need} />;
    case "error":
    case "unwatched":
      return <FolderProblem need={need} />;
    case "kept":
      return (
        <Row
          icon={<CircleDot className="size-4" aria-hidden="true" />}
          text={m.needs_kept({ folder: need.folder.label, device: need.device.name })}
          action={
            <Link
              to="/folders/$folderId/devices/$deviceId"
              params={{ folderId: need.folder.id, deviceId: need.device.id }}
            >
              {m.needs_kept_action()}
            </Link>
          }
        />
      );
    case "invitation":
      return (
        <Row
          icon={<Smartphone className="size-4" aria-hidden="true" />}
          text={m.needs_invitation({ folder: need.folder.label, device: need.device.name })}
          action={
            <Link to="/folders/$folderId" params={{ folderId: need.folder.id }}>
              {m.needs_invitation_action()}
            </Link>
          }
        />
      );
    case "never":
      return (
        <Row
          icon={<Unplug className="size-4" aria-hidden="true" />}
          text={m.needs_never({ device: need.device.name })}
          action={<Link to="/devices">{m.needs_update_action()}</Link>}
        />
      );
    case "updates":
      return (
        <Row
          icon={<MonitorUp className="size-4" aria-hidden="true" />}
          text={updatesText(need.devices, zentrale)}
          action={<Link to="/devices">{m.needs_update_action()}</Link>}
        />
      );
  }
}

/** Everything only the person can settle, one row per case; or one calm line. */
export function NeedsCard({ needs, zentrale }: { needs: Need[]; zentrale: string }) {
  if (needs.length === 0) {
    return (
      <Card className="flex items-center gap-3 px-5 py-4">
        <span className="grid size-8 shrink-0 place-items-center rounded-full bg-ok-surface text-ok">
          <Check className="size-4" aria-hidden="true" />
        </span>
        <p className="text-sm">
          <span className="font-medium">{m.needs_nothing()}</span>{" "}
          <span className="text-muted-foreground">{m.needs_nothing_text()}</span>
        </p>
      </Card>
    );
  }
  return <OpenNeeds needs={needs} zentrale={zentrale} />;
}

/** The heading with the count folds the rows in and out; the browser remembers which. */
function OpenNeeds({ needs, zentrale }: { needs: Need[]; zentrale: string }) {
  const [chosen, setChosen] = useState(() => loadNeedsOpen(localStorage));
  const open = chosen ?? urgent(needs);
  const toggle = () => {
    setChosen(!open);
    saveNeedsOpen(localStorage, !open);
  };
  return (
    <Card aria-labelledby="needs-title" className="flex flex-col">
      <h2 className="text-base font-semibold">
        <button
          type="button"
          aria-expanded={open}
          aria-controls="needs-list"
          onClick={toggle}
          className="flex w-full cursor-pointer items-center gap-2 rounded-xl px-5 py-3 text-left hover:bg-subtle"
        >
          <span id="needs-title">{m.needs_title()}</span>
          <Badge tone="warn" className="tabular-nums">
            {needs.length}
          </Badge>
          <ChevronRight
            className={cn(
              "ml-auto size-4 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none",
              open && "rotate-90",
            )}
            aria-hidden="true"
          />
        </button>
      </h2>
      <ul id="needs-list" hidden={!open} className="px-5 pb-1">
        {needs.map((need) => (
          <NeedRow key={needKey(need)} need={need} zentrale={zentrale} />
        ))}
      </ul>
    </Card>
  );
}
