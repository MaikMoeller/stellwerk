import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { WhyItem } from "../../api/types";
import { api } from "../../backend";
import { refresh, statusQuery } from "../../backend/queries";
import { errorMessage } from "../../lib/errors";
import { type Action, actionLabel, actionsFor, confirmLabel, consequence } from "../../lib/why";
import { m } from "../../paraglide/messages.js";
import { Button } from "../ui/button";
import type { TreeContext } from "./context";

/** Was sich an einer eigenen Änderung des Geräts tun lässt; ein Klick fragt erst nach. */
export function FileActions({ item, context }: { item: WhyItem; context: TreeContext }) {
  const { why, folder, device } = context;
  const [asked, setAsked] = useState<Action>();
  const queryClient = useQueryClient();
  const run = useMutation({
    mutationFn: async (action: Action) => {
      if (action === "useServer") await api.revert(folder.id, device.id);
      else
        await api.applyShares([{ folderId: folder.id, deviceId: device.id, mode: "sendReceive" }]);
    },
    onSuccess: async (_, action) => {
      context.onDone(action);
      await Promise.all([
        refresh(queryClient),
        queryClient.invalidateQueries({ queryKey: statusQuery.queryKey }),
        queryClient.invalidateQueries({ queryKey: ["why", folder.id, device.id] }),
      ]);
    },
  });
  const actions = actionsFor(item, why);
  if (actions.length === 0 || context.done) return null;
  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-wrap gap-2">
        {actions.map((action) => (
          <Button
            key={action}
            size="sm"
            variant="outline"
            aria-expanded={asked === action}
            disabled={run.isPending}
            onClick={() => {
              run.reset();
              setAsked(asked === action ? undefined : action);
            }}
          >
            {actionLabel(action)}
          </Button>
        ))}
      </div>
      {asked && (
        <section
          aria-label={actionLabel(asked)}
          className="flex max-w-2xl flex-col gap-3 rounded-lg border border-warn-border bg-card p-3 text-[13px]"
        >
          <p>{consequence(asked, why, device.name, context.ownChanges)}</p>
          {run.error && (
            <p role="alert" className="text-danger">
              {errorMessage(run.error)}
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            <Button size="sm" disabled={run.isPending} onClick={() => run.mutate(asked)}>
              {confirmLabel(asked)}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={run.isPending}
              onClick={() => setAsked(undefined)}
            >
              {m.cancel()}
            </Button>
          </div>
        </section>
      )}
    </div>
  );
}
