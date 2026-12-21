import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Smartphone } from "lucide-react";
import type { Device, PendingPhone } from "../api/types";
import { api } from "../backend";
import { refresh, statusQuery } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { nowSeconds, since } from "../lib/format";
import { idStart } from "../lib/phones";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";

/**
 * A phone that knocked at the hub with its Syncthing ID. It is let in after comparing the ID
 * with the one the app shows; the start of it is set apart, that is what people compare.
 */
export function PendingPhoneRow({
  phone,
  onAdded,
}: {
  phone: PendingPhone;
  onAdded?: (device: Device) => void;
}) {
  const queryClient = useQueryClient();
  const settled = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: statusQuery.queryKey }),
      refresh(queryClient),
    ]);
  const name = phone.name || m.phone_unnamed();
  const accept = useMutation({
    mutationFn: () => api.addPhone(phone.syncthingId),
    onSuccess: async (device) => {
      await settled();
      onAdded?.(device);
    },
  });
  const dismiss = useMutation({
    mutationFn: () => api.dismissPhone(phone.syncthingId),
    onSuccess: settled,
  });
  const error = accept.error ?? dismiss.error;
  const busy = accept.isPending || dismiss.isPending;
  const start = idStart(phone.syncthingId);
  return (
    <li className="flex flex-wrap items-center gap-3 py-3 first:pt-1 last:pb-1">
      <div className="grid size-8 shrink-0 place-items-center rounded-lg bg-muted">
        <Smartphone className="size-4" aria-hidden="true" />
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="font-medium">{name}</span>
        <span className="text-[13px] text-muted-foreground">
          {m.phone_knock_meta({
            address: phone.address,
            since: since(nowSeconds() - phone.since),
          })}
        </span>
        <span className="text-[13px] break-all">
          {m.phone_id_label()}{" "}
          <span className="font-mono">
            <strong>{start}</strong>
            {phone.syncthingId.slice(start.length)}
          </span>
        </span>
        {error && <span className="text-[13px] text-danger">{errorMessage(error)}</span>}
      </div>
      <div className="flex gap-2">
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onClick={() => dismiss.mutate()}
          aria-label={m.waiting_reject_device({ device: name })}
        >
          {m.waiting_reject()}
        </Button>
        <Button
          size="sm"
          disabled={busy}
          onClick={() => accept.mutate()}
          aria-label={m.phone_accept_device({ device: name })}
        >
          {m.phone_accept()}
        </Button>
      </div>
    </li>
  );
}
