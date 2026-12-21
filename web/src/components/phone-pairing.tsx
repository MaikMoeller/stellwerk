import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Device } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh, statusQuery } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { SYNCTHING_FORK_FDROID, SYNCTHING_FORK_URL } from "../lib/phones";
import { m } from "../paraglide/messages.js";
import { CopyableCode } from "./copyable-code";
import { PendingPhoneRow } from "./pending-phones";
import { QrCode } from "./qr-code";
import { Button } from "./ui/button";
import { Field, Input } from "./ui/input";

/** How often the dialog asks whether a phone knocked: as fast as the agent's pairing. */
const POLL_MS = 2_000;

/**
 * Pairing a phone with Syncthing-Fork: it scans the hub's device ID, gets the hub's address
 * and knocks; the Zentrale lists the knock for comparing and accepting. Typing the phone's ID
 * works too, for a phone that cannot reach the hub yet.
 */
export function PhonePairing({ onAdded }: { onAdded: (device: Device) => void }) {
  const { data: overview } = useQuery(overviewQuery);
  const { data: live } = useQuery({ ...statusQuery, refetchInterval: POLL_MS });
  const pending = live?.pending ?? [];
  const step = "text-sm font-medium";
  return (
    <div className="flex flex-col gap-4">
      <p className="text-[13px] text-muted-foreground">{m.phone_intro()}</p>
      <div className="flex flex-col gap-1">
        <span className={step}>{m.phone_step_install()}</span>
        <span className="flex gap-3 text-[13px]">
          <a href={SYNCTHING_FORK_FDROID} target="_blank" rel="noreferrer" className="underline">
            {m.phone_get_fdroid()}
          </a>
          <a href={SYNCTHING_FORK_URL} target="_blank" rel="noreferrer" className="underline">
            {m.phone_get_github()}
          </a>
        </span>
      </div>
      {overview && (
        <div className="flex flex-col gap-2">
          <span className={step}>{m.phone_step_scan()}</span>
          <div className="flex flex-col gap-4 sm:flex-row sm:items-center">
            <QrCode text={overview.hub.syncthingId} label={m.phone_qr_label()} />
            <div className="flex w-full min-w-0 flex-col gap-1 sm:flex-1">
              <span className="text-xs text-muted-foreground">{m.phone_hub_id()}</span>
              <CopyableCode text={overview.hub.syncthingId} label={m.phone_copy_id()} />
            </div>
          </div>
          <span className={step}>{m.phone_step_address()}</span>
          <CopyableCode text={overview.hub.address} label={m.phone_copy_address()} />
        </div>
      )}
      <div className="flex flex-col gap-2">
        <span className={step}>{m.phone_step_approve()}</span>
        {pending.length === 0 ? (
          <div className="flex items-center gap-3 rounded-lg border border-dashed border-border-strong p-3">
            <span className="size-2.5 animate-pulse rounded-full bg-info-accent" />
            <span className="text-[13px] text-muted-foreground">{m.phone_waiting_none()}</span>
          </div>
        ) : (
          <ul aria-label={m.phone_knocked()} className="flex flex-col divide-y divide-border">
            {pending.map((phone) => (
              <PendingPhoneRow key={phone.syncthingId} phone={phone} onAdded={onAdded} />
            ))}
          </ul>
        )}
      </div>
      <PasteId onAdded={onAdded} />
    </div>
  );
}

/** The phone's device ID, pasted: the Zentrale checks it and the hub then takes the phone. */
function PasteId({ onAdded }: { onAdded: (device: Device) => void }) {
  const queryClient = useQueryClient();
  const [id, setId] = useState("");
  const add = useMutation({
    mutationFn: () => api.addPhone(id.trim()),
    onSuccess: async (device) => {
      await refresh(queryClient);
      onAdded(device);
    },
  });
  return (
    <form
      className="flex flex-col gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        if (id.trim()) add.mutate();
      }}
    >
      <Field label={m.phone_paste_label()}>
        {(fieldId) => (
          <div className="flex gap-2">
            <Input
              id={fieldId}
              value={id}
              onChange={(e) => setId(e.target.value)}
              placeholder={m.phone_paste_placeholder()}
              className="font-mono"
              autoComplete="off"
              spellCheck={false}
            />
            <Button type="submit" variant="outline" disabled={!id.trim() || add.isPending}>
              {m.phone_paste_add()}
            </Button>
          </div>
        )}
      </Field>
      {add.error && <span className="text-sm text-danger">{errorMessage(add.error)}</span>}
    </form>
  );
}
