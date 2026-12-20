import { useMutation, useQueryClient } from "@tanstack/react-query";
import { RefreshCw } from "lucide-react";
import type { Live, Overview } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { selfUpdatable } from "../lib/devices";
import { byCount } from "../lib/i18n";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";

/** How many of the updates the Zentrale accepted. */
type Outcome = { sent: number; failed: number };

async function updateEach(ids: readonly string[]): Promise<Outcome> {
  const results = await Promise.allSettled(ids.map((id) => api.updateAgent(id)));
  const failed = results.filter((r) => r.status === "rejected").length;
  return { sent: results.length - failed, failed };
}

/** Updates every agent that can do it itself at once; the others keep their own row. */
export function UpdateAll({ overview, live }: { overview: Overview; live: Live | undefined }) {
  const queryClient = useQueryClient();
  const devices = selfUpdatable(overview.devices, live, overview.version);
  const update = useMutation({
    mutationFn: updateEach,
    onSettled: () => refresh(queryClient),
  });
  if (devices.length === 0 && !update.data) return null;
  const outcome = update.data;
  return (
    <div className="flex flex-wrap items-center gap-2">
      {devices.length > 0 && (
        <Button
          variant="outline"
          onClick={() => update.mutate(devices.map((d) => d.id))}
          disabled={update.isPending}
        >
          <RefreshCw aria-hidden="true" />
          {m.update_all({ count: devices.length, version: overview.version })}
        </Button>
      )}
      <span className="text-[13px] text-muted-foreground" role="status">
        {update.isPending
          ? m.update_running()
          : outcome &&
            (outcome.failed === 0
              ? byCount(outcome.sent, m.update_all_sent_one, () =>
                  m.update_all_sent_other({ count: outcome.sent }),
                )
              : m.update_all_failed({ sent: outcome.sent, failed: outcome.failed }))}
      </span>
    </div>
  );
}
