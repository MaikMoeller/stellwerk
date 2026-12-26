import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Radar } from "lucide-react";
import type { PendingPhone, WaitingDevice } from "../api/types";
import { api } from "../backend";
import { refresh, statusQuery } from "../backend/queries";
import { nowSeconds, osLabel, since } from "../lib/format";
import { m } from "../paraglide/messages.js";
import { PendingPhoneRow } from "./pending-phones";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { ErrorNote } from "./ui/feedback";

/**
 * Devices in the LAN that came without a code (LAN pairing), and phones that knocked at the hub
 * with its device ID. They are let in here, after comparing the fingerprint or ID with the one
 * the device shows.
 */
export function WaitingDevices({
  waiting,
  phones,
}: {
  waiting: readonly WaitingDevice[];
  phones: readonly PendingPhone[];
}) {
  if (waiting.length === 0 && phones.length === 0) return null;
  return (
    <Card aria-labelledby="waiting-title" className="flex flex-col gap-3 px-5 py-4">
      <div className="flex flex-col gap-0.5">
        <h2 id="waiting-title" className="text-base font-semibold">
          {m.waiting_title()}
        </h2>
        <p className="text-[13px] text-muted-foreground">{m.waiting_description()}</p>
      </div>
      <ul className="flex flex-col divide-y divide-border">
        {waiting.map((device) => (
          <WaitingRow key={device.fingerprint} device={device} />
        ))}
        {phones.map((phone) => (
          <PendingPhoneRow key={phone.syncthingId} phone={phone} />
        ))}
      </ul>
    </Card>
  );
}

function WaitingRow({ device }: { device: WaitingDevice }) {
  const queryClient = useQueryClient();
  const onSuccess = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: statusQuery.queryKey }),
      refresh(queryClient),
    ]);
  const approve = useMutation({
    mutationFn: () => api.approveWaiting(device.fingerprint),
    onSuccess,
  });
  const reject = useMutation({
    mutationFn: () => api.rejectWaiting(device.fingerprint),
    onSuccess,
  });
  const error = approve.error ?? reject.error;
  const busy = approve.isPending || reject.isPending;
  return (
    <li className="flex flex-wrap items-center gap-3 py-3 first:pt-1 last:pb-1">
      <div className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted">
        <Radar className="size-4" aria-hidden="true" />
      </div>
      {/* At least 220 px for the text: on a phone the buttons move below it. */}
      <div className="flex min-w-0 flex-1 basis-[220px] flex-col gap-0.5">
        <span className="font-medium">{device.name}</span>
        <span className="text-[13px] text-muted-foreground">
          {m.waiting_meta({ os: osLabel(device.os), since: since(nowSeconds() - device.since) })}
        </span>
        <span className="text-[13px]">
          {m.waiting_fingerprint()}{" "}
          <span className="font-mono tracking-wide whitespace-nowrap">{device.fingerprint}</span>
        </span>
        <ErrorNote error={error} className="text-[13px]" />
      </div>
      <div className="flex gap-2">
        <Button
          variant="outline"
          size="sm"
          className="min-w-24"
          disabled={busy}
          onClick={() => reject.mutate()}
          aria-label={m.waiting_reject_device({ device: device.name })}
        >
          {m.waiting_reject()}
        </Button>
        <Button
          size="sm"
          className="min-w-24"
          disabled={busy}
          onClick={() => approve.mutate()}
          aria-label={m.waiting_approve_device({ device: device.name })}
        >
          {m.waiting_approve()}
        </Button>
      </div>
    </li>
  );
}
