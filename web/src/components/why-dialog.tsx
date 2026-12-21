import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleCheck, Info, TriangleAlert } from "lucide-react";
import { useState } from "react";
import type { Device, Folder, Live, Why } from "../api/types";
import { api } from "../backend";
import { refresh, statusQuery, whyQuery } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { completion, syncProgress } from "../lib/live";
import { cn } from "../lib/utils";
import {
  type Action,
  actionConsequence,
  actionLabel,
  type Context,
  confirmLabel,
  type Summary,
  summarize,
} from "../lib/why";
import type { Missing } from "../lib/why-list";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Dialog, DialogContent } from "./ui/dialog";
import { WhyItems } from "./why-items";

const TONE = {
  ok: { Icon: CircleCheck, box: "border-ok-border bg-ok-surface text-ok-foreground" },
  info: { Icon: Info, box: "border-info-border bg-info text-info-foreground" },
  warn: { Icon: TriangleAlert, box: "border-warn-border bg-warn text-warn-foreground" },
} as const;

/** The answer first: one sentence, whether it is bad, and the notes. */
function Answer({ summary }: { summary: Summary }) {
  const { Icon, box } = TONE[summary.tone];
  return (
    <div className={cn("flex gap-3 rounded-lg border p-4", box)} role="status">
      <Icon className="mt-0.5 size-5 shrink-0" aria-hidden="true" />
      <div className="flex flex-col gap-1.5">
        <p className="font-semibold">{summary.headline}</p>
        <p className="text-sm">{summary.detail}</p>
        {summary.notes.map((note) => (
          <p key={note} className="text-[13px] opacity-90">
            {note}
          </p>
        ))}
      </div>
    </div>
  );
}

/** The actions with what each does; one click asks once more before anything happens. */
function Actions({
  why,
  context,
  folder,
  actions,
  onDone,
}: {
  why: Why;
  context: Context;
  folder: Folder;
  actions: Action[];
  onDone: (action: Action) => void;
}) {
  const [chosen, setChosen] = useState<Action>();
  const queryClient = useQueryClient();
  const device = context.device;
  const run = useMutation({
    mutationFn: async (action: Action) => {
      if (action === "useServer") return api.revert(folder.id, device.id);
      await api.applyShares([{ folderId: folder.id, deviceId: device.id, mode: "sendReceive" }]);
      return [];
    },
    onSuccess: async (_, action) => {
      setChosen(undefined);
      onDone(action);
      await Promise.all([
        refresh(queryClient),
        queryClient.invalidateQueries({ queryKey: statusQuery.queryKey }),
        queryClient.invalidateQueries({ queryKey: ["why", folder.id, device.id] }),
      ]);
    },
  });
  return (
    <div className="flex flex-col gap-2">
      {actions.map((action, index) => (
        <div
          key={action}
          className={cn(
            "flex flex-col gap-2 rounded-lg border p-3",
            index === 0 && actions.length > 1 ? "border-primary" : "border-border",
          )}
        >
          <div className="flex flex-wrap items-center gap-2">
            <Button
              size="sm"
              variant={index === 0 ? "default" : "outline"}
              onClick={() => setChosen(action)}
              disabled={run.isPending}
            >
              {actionLabel(action, device.name)}
            </Button>
            {index === 0 && actions.length > 1 && (
              <span className="text-xs font-medium text-muted-foreground">
                {m.why_recommended()}
              </span>
            )}
          </div>
          <p className="text-[13px] text-muted-foreground">
            {actionConsequence(action, why, context)}
          </p>
          {chosen === action && (
            <div className="flex flex-wrap gap-2">
              <Button size="sm" onClick={() => run.mutate(action)} disabled={run.isPending}>
                {confirmLabel(action, why, context)}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setChosen(undefined)}>
                {m.cancel()}
              </Button>
            </div>
          )}
        </div>
      ))}
      {!why.canRevert && why.mode === "receiveOnly" && (
        <p className="text-xs text-muted-foreground">{m.why_no_revert({ device: device.name })}</p>
      )}
      {run.error && <p className="text-sm text-danger">{errorMessage(run.error)}</p>}
    </div>
  );
}

/** What happened after an action; the answer below follows as the device catches up. */
function Done({ action, device }: { action: Action; device: string }) {
  return (
    <p
      role="status"
      className="rounded-lg border border-ok-border bg-ok-surface p-3 text-sm text-ok-foreground"
    >
      {action === "useServer"
        ? m.why_done_use_server({ device })
        : m.why_done_keep_device({ device })}
    </p>
  );
}

/** How many files the first answer lists; "load more" asks for four times as many. */
const FIRST_LIMIT = 1_000;
const MAX_LIMIT = 5_000;

function WhyBody({
  folder,
  context,
  hub,
}: {
  folder: Folder;
  context: Context;
  /** What the server counts as missing on the device, its own changes included. */
  hub: Missing;
}) {
  const [limit, setLimit] = useState(FIRST_LIMIT);
  const query = useQuery({
    ...whyQuery(folder.id, context.device.id, limit),
    placeholderData: (previous) => previous,
  });
  const [done, setDone] = useState<Action>();
  if (query.error) {
    return (
      <p className="text-sm text-danger">
        {m.why_failed_to_load({ error: errorMessage(query.error) })}
      </p>
    );
  }
  if (!query.data) {
    return (
      <p className="text-sm text-muted-foreground">
        {m.why_loading({ device: context.device.name })}
      </p>
    );
  }
  const why = query.data;
  const canLoadMore = limit < MAX_LIMIT;
  const summary = summarize(why, { ...context, canLoadMore });
  return (
    <>
      {done && <Done action={done} device={context.device.name} />}
      <Answer summary={summary} />
      {!context.device.managed && (
        <p className="text-xs text-muted-foreground">
          {m.why_phone({ device: context.device.name })}
        </p>
      )}
      {summary.actions.length > 0 && !done && context.device.managed && (
        <Actions
          why={why}
          context={context}
          folder={folder}
          actions={summary.actions}
          onDone={setDone}
        />
      )}
      <WhyItems
        why={why}
        context={context}
        missing={hub}
        onMore={
          why.truncated && canLoadMore ? () => setLimit(Math.min(limit * 4, MAX_LIMIT)) : undefined
        }
      />
    </>
  );
}

/** "Why not 100 %?" for one folder on one device, loaded when it opens. */
export function WhyDialog({
  folder,
  device,
  devices,
  live,
  open,
  onOpenChange,
}: {
  folder: Folder;
  device: Device;
  devices: readonly Device[];
  live: Live | undefined;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const reported = live?.devices[device.id];
  const own = reported?.folders[folder.id];
  const localChanges = own?.localChanges ?? 0;
  const lastKnown =
    !device.online && reported
      ? { count: own?.localChangesOnHub ?? localChanges, at: reported.at }
      : undefined;
  const missing = syncProgress(live, folder.id, device.id)?.missing ?? 0;
  const done = completion(live, folder.id, device.id);
  const hub = { items: done?.needItems ?? 0, bytes: done?.needBytes ?? 0 };
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        title={m.why_subtitle({ folder: folder.label, device: device.name })}
        className="max-w-2xl"
      >
        {open && (
          <WhyBody
            folder={folder}
            context={{ device, devices, localChanges, missing, lastKnown }}
            hub={hub}
          />
        )}
      </DialogContent>
    </Dialog>
  );
}
