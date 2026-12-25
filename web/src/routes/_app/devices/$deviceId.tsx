import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";
import { Smartphone } from "lucide-react";
import type { ReactNode } from "react";
import type { Device, Live, Overview } from "../../../api/types";
import { overviewQuery, statusQuery } from "../../../backend/queries";
import { AgentUpdate } from "../../../components/agent-update";
import { DeviceActions } from "../../../components/device-actions";
import { lastSeen, StateBadge, statusLine } from "../../../components/device-card";
import { DeviceIcon } from "../../../components/device-icon";
import { LoadState, StatusError } from "../../../components/load-state";
import { ModeIcon } from "../../../components/mode-menu";
import { PageTitle } from "../../../components/page-title";
import { Card } from "../../../components/ui/card";
import { deviceMeta, deviceState } from "../../../lib/device-state";
import { nowSeconds } from "../../../lib/format";
import { shareStatus } from "../../../lib/live";
import { modeLabel } from "../../../lib/matrix";
import { appFolderType } from "../../../lib/phones";
import { m } from "../../../paraglide/messages.js";

export const Route = createFileRoute("/_app/devices/$deviceId")({ component: DevicePage });

function DevicePage() {
  const { deviceId } = Route.useParams();
  const { data: overview, error } = useQuery(overviewQuery);
  const { data: live, error: liveError } = useQuery(statusQuery);
  if (!overview) return <LoadState error={error} />;
  const device = overview.devices.find((d) => d.id === deviceId);
  if (!device) {
    return (
      <p className="text-muted-foreground">
        {m.device_gone()}{" "}
        <Link to="/devices" className="underline">
          {m.device_back()}
        </Link>
      </p>
    );
  }
  const now = nowSeconds();
  return (
    <>
      <PageTitle title={device.name} />
      <nav
        aria-label={m.folder_breadcrumb()}
        className="flex items-center gap-2 text-[13px] text-muted-foreground"
      >
        <Link to="/devices" className="hover:underline">
          {m.devices_title()}
        </Link>
        <span>/</span>
        <span className="text-foreground">{device.name}</span>
      </nav>
      <div className="flex items-start gap-3.5">
        <div className="grid size-11 shrink-0 place-items-center rounded-xl bg-muted">
          <DeviceIcon kind={device.kind} className="size-5" />
        </div>
        <div className="flex min-w-0 flex-1 flex-col gap-1">
          <h1 className="truncate font-mono text-2xl font-semibold tracking-tight">
            {device.name}
          </h1>
          <div className="flex flex-wrap items-center gap-2 text-[13px] text-muted-foreground">
            <StateBadge state={deviceState(overview, live, device, now)} />
            <span>{deviceMeta(device)}</span>
          </div>
        </div>
        <DeviceActions device={device} />
      </div>
      <StatusError live={live} error={liveError} />
      {device.managed ? (
        <AgentUpdate overview={overview} live={live} device={device} />
      ) : (
        <p className="flex items-start gap-2 text-[13px] text-muted-foreground">
          <Smartphone className="mt-0.5 size-4 shrink-0" aria-hidden="true" />
          {m.phone_badge_hint()}
        </p>
      )}
      <Facts overview={overview} live={live} device={device} now={now} />
      <DeviceFolders overview={overview} live={live} device={device} />
    </>
  );
}

function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-0.5">
      <dt className="text-xs text-muted-foreground">{label}</dt>
      <dd className="min-w-0 break-words">{children}</dd>
    </div>
  );
}

/** What the device is and how it is doing, in short facts. */
function Facts({
  overview,
  live,
  device,
  now,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
  now: number;
}) {
  return (
    <Card aria-label={m.device_facts()} className="p-5">
      <dl className="grid grid-cols-[repeat(auto-fill,minmax(min(100%,200px),1fr))] gap-4 text-sm">
        <Fact label={m.devices_column_status()}>{statusLine(overview, live, device)}</Fact>
        <Fact label={m.devices_column_seen()}>{lastSeen(device, now)}</Fact>
        <Fact label={m.waiting_fingerprint()}>
          <span className="font-mono break-all">{device.fingerprint}</span>
        </Fact>
        <Fact label={m.device_syncthing()}>
          <span className="font-mono">{device.syncthingVersion || "–"}</span>
        </Fact>
      </dl>
    </Card>
  );
}

/**
 * The folders on the device: mode, path and progress, each leading to its folder. A phone shows
 * the folder type to pick in its app instead of the path.
 */
function DeviceFolders({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  const shares = overview.shares.filter((s) => s.deviceId === device.id);
  return (
    <Card aria-labelledby="device-folders" className="overflow-hidden">
      <h2 id="device-folders" className="border-b border-border px-5 py-4 text-base font-semibold">
        {m.nav_folders()}
      </h2>
      {shares.length === 0 ? (
        <p className="px-5 py-6 text-muted-foreground">{m.device_folders_none()}</p>
      ) : (
        <ul>
          {shares.map((share) => {
            const folder = overview.folders.find((f) => f.id === share.folderId);
            if (!folder) return null;
            return (
              <li
                key={folder.id}
                className="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-muted px-5 py-3 last:border-b-0"
              >
                <div className="flex min-w-0 flex-1 basis-[200px] flex-col">
                  <Link
                    to="/folders/$folderId"
                    params={{ folderId: folder.id }}
                    className="py-0.5 font-medium hover:underline"
                  >
                    {folder.label}
                  </Link>
                  {device.managed ? (
                    <span className="truncate font-mono text-xs text-muted-foreground">
                      {share.path}
                    </span>
                  ) : (
                    // The phone picks the path in its app; Stellwerk never sees it.
                    <span className="text-xs text-muted-foreground">
                      {appFolderType(share.mode)}
                    </span>
                  )}
                </div>
                <span className="inline-flex items-center gap-1.5 text-sm">
                  <ModeIcon mode={share.mode} />
                  {modeLabel(share.mode)}
                </span>
                <span className="basis-full text-[13px] text-muted-foreground sm:basis-[220px]">
                  {shareStatus(device, live, folder.id, overview.revision)}
                </span>
              </li>
            );
          })}
        </ul>
      )}
    </Card>
  );
}
