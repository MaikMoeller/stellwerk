import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { Device, Live, Overview } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { agentOutdated, canSelfUpdate } from "../lib/devices";
import { errorMessage } from "../lib/errors";
import { updateCommand } from "../lib/pairing";
import { m } from "../paraglide/messages.js";
import { CopyableCode } from "./copyable-code";
import { Button } from "./ui/button";

/** Updating a device's agent from the Zentrale, and what to say about it. */
export function useAgentUpdate(overview: Overview, live: Live | undefined, device: Device) {
  const queryClient = useQueryClient();
  const update = useMutation({
    mutationFn: (_version: string) => api.updateAgent(device.id),
    onSuccess: () => refresh(queryClient),
  });
  const due = device.approved && agentOutdated(device, overview.version);
  const canUpdate = canSelfUpdate(device, live);
  // For this version only: the component outlives the update, and the Zentrale can move on.
  const updated = update.isSuccess && update.variables === overview.version;
  const status = () => {
    if (!device.online) return m.update_offline();
    if (update.isError) return errorMessage(update.error);
    if (update.isPending) return m.update_running();
    return updated ? m.update_sent() : m.update_hint();
  };
  return {
    due,
    canUpdate,
    status,
    started: !update.isIdle,
    start: () => update.mutate(overview.version),
    disabled: !device.online || update.isPending || updated,
  };
}

/** Tells that a device's agent is older than the Zentrale and updates it, or shows how to. */
export function AgentUpdate({
  overview,
  live,
  device,
}: {
  overview: Overview;
  live: Live | undefined;
  device: Device;
}) {
  const update = useAgentUpdate(overview, live, device);
  if (!update.due) return null;
  return (
    <div className="mt-1 flex flex-col gap-1 text-xs">
      <span className="font-medium">
        {m.update_available()} ·{" "}
        {m.update_versions({ from: device.agentVersion, to: overview.version })}
      </span>
      {update.canUpdate ? (
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="outline" size="sm" onClick={update.start} disabled={update.disabled}>
            {m.update_button()}
          </Button>
          <span className="text-muted-foreground" role="status">
            {update.status()}
          </span>
        </div>
      ) : (
        <ManualUpdate device={device} version={overview.version} />
      )}
    </div>
  );
}

/** The command for the device's terminal, for agents that cannot update themselves. */
function ManualUpdate({ device, version }: { device: Device; version: string }) {
  const windows = device.os === "windows";
  const command = updateCommand(windows ? "windows" : "linux", window.location.origin, version);
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-muted-foreground">
        {windows ? m.update_manual_windows() : m.update_manual()}
      </span>
      <CopyableCode text={command} label={m.update_copy_command({ device: device.name })} />
    </div>
  );
}
