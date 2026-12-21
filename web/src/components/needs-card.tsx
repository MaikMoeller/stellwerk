import { Link } from "@tanstack/react-router";
import {
  Check,
  CircleDot,
  MonitorUp,
  Radar,
  Smartphone,
  TriangleAlert,
  Unplug,
} from "lucide-react";
import type { ReactNode } from "react";
import type { Device } from "../api/types";
import { type Need, needKey } from "../lib/needs";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Card } from "./ui/card";

/** The warning colour sits on the button only; the row itself stays calm. */
const actionClass = "border-warn-border bg-warn text-warn-foreground hover:bg-warn/70";

function Row({ icon, text, action }: { icon: ReactNode; text: ReactNode; action: ReactNode }) {
  return (
    <li className="flex flex-wrap items-center gap-3 border-t border-border py-3 first:border-0">
      <span className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted text-muted-foreground">
        {icon}
      </span>
      <p className="min-w-48 flex-1 text-sm">{text}</p>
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

function NeedRow({ need, zentrale }: { need: Need; zentrale: string }) {
  const warn = <TriangleAlert className="size-4" aria-hidden="true" />;
  switch (need.kind) {
    case "conflict":
      return (
        <Row
          icon={warn}
          text={m.needs_conflict({ folder: need.folder.label, file: need.conflict.original })}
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
    case "error":
      return (
        <Row
          icon={warn}
          text={m.needs_error({
            folder: need.folder.label,
            device: need.device,
            message: need.message,
          })}
          action={
            <Link to="/folders/$folderId" params={{ folderId: need.folder.id }}>
              {m.needs_error_action()}
            </Link>
          }
        />
      );
    case "kept":
      return (
        <Row
          icon={<CircleDot className="size-4" aria-hidden="true" />}
          text={m.needs_kept({ folder: need.folder.label, device: need.device.name })}
          action={
            <Link
              to="/folders/$folderId"
              params={{ folderId: need.folder.id }}
              search={{ why: need.device.id }}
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
  return (
    <Card aria-labelledby="needs-title" className="flex flex-col px-5 pt-4 pb-1">
      <h2 id="needs-title" className="text-base font-semibold">
        {m.needs_title()}
      </h2>
      <ul>
        {needs.map((need) => (
          <NeedRow key={needKey(need)} need={need} zentrale={zentrale} />
        ))}
      </ul>
    </Card>
  );
}
