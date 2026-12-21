import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Check, Database } from "lucide-react";
import { useState } from "react";
import type { Live, Overview } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { byCount } from "../lib/i18n";
import {
  type CellMode,
  cycleCell,
  type Draft,
  type DraftPaths,
  draftChanges,
  matrixDevices,
  modeLabel,
  newShares,
  offlineChanges,
  setCell,
} from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { MatrixCards } from "./matrix-cards";
import { CELL_STYLE, ModeIcon } from "./matrix-cell";
import { MatrixTable } from "./matrix-table";
import { NewSharePaths } from "./new-share-paths";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { WhyDialog } from "./why-dialog";

export function Legend() {
  return (
    <div className="flex flex-wrap gap-3 text-xs text-muted-strong">
      {(["sendReceive", "sendOnly", "receiveOnly", "off"] as const).map((mode) => (
        <span key={mode} className="inline-flex items-center gap-1.5">
          <span
            className={cn(
              "grid size-[22px] place-items-center rounded-[5px] border",
              CELL_STYLE[mode],
            )}
          >
            <ModeIcon mode={mode} />
          </span>
          {mode === "sendOnly"
            ? m.mode_legend_send()
            : mode === "receiveOnly"
              ? m.mode_legend_receive()
              : modeLabel(mode)}
        </span>
      ))}
    </div>
  );
}

/** Folders × devices. Clicks collect in a draft; "Anwenden" sends it as one revision. */
export function Matrix({ overview, live }: { overview: Overview; live: Live | undefined }) {
  const [draft, setDraft] = useState<Draft>(new Map());
  const [paths, setPaths] = useState<DraftPaths>({});
  const [toast, setToast] = useState("");
  const queryClient = useQueryClient();
  const devices = matrixDevices(overview);
  const changes = draftChanges(overview, draft, paths);
  const added = newShares(overview, draft);
  const discard = () => {
    setDraft(new Map());
    setPaths({});
  };
  const offline = offlineChanges(overview, draft);

  const apply = useMutation({
    mutationFn: () => api.applyShares(changes),
    onSuccess: async () => {
      setToast(
        offline > 0
          ? byCount(
              offline,
              () => m.matrix_applied_waiting_one({ now: changes.length - offline }),
              () =>
                m.matrix_applied_waiting_other({ now: changes.length - offline, waiting: offline }),
            )
          : m.matrix_applied_all(),
      );
      await refresh(queryClient);
      discard();
    },
  });
  const cycle = (folderId: string, deviceId: string) => {
    setToast("");
    setDraft(cycleCell(overview, draft, folderId, deviceId));
  };
  const set = (folderId: string, deviceId: string, mode: CellMode) => {
    setToast("");
    setDraft(setCell(overview, draft, folderId, deviceId, mode));
  };
  const [asked, setAsked] = useState<{ folderId: string; deviceId: string }>();
  const why = (folderId: string, deviceId: string) => setAsked({ folderId, deviceId });

  return (
    <Card aria-labelledby="matrix-title" className="overflow-hidden">
      <div className="flex flex-wrap items-start justify-between gap-3 border-b border-border px-5 py-4">
        <div className="flex flex-col gap-1">
          <h2 id="matrix-title" className="text-base font-semibold">
            {m.matrix_title()}
          </h2>
          <p className="text-[13px] text-muted-foreground">
            <span className="sm:hidden">{m.matrix_hint_list()}</span>
            <span className="max-sm:hidden">{m.matrix_hint()}</span>
          </p>
        </div>
        <Legend />
      </div>

      {changes.length > 0 && (
        <DraftBar
          changes={changes.length}
          offline={offline}
          onDiscard={discard}
          onApply={() => apply.mutate()}
          applying={apply.isPending}
        />
      )}
      {added.length > 0 && (
        <NewSharePaths
          shares={added}
          folders={overview.folders}
          devices={devices}
          paths={paths}
          onChange={(key, path) => setPaths((current) => ({ ...current, [key]: path }))}
        />
      )}
      {apply.error && (
        <p className="border-b border-border bg-danger-surface px-5 py-3 text-danger">
          {errorMessage(apply.error)}
        </p>
      )}
      {toast && changes.length === 0 && (
        <div className="flex items-center gap-2.5 border-b border-ok-border bg-ok-surface px-5 py-3 text-ok-foreground">
          <Check className="size-4" strokeWidth={2.4} aria-hidden="true" />
          <span>{toast}</span>
        </div>
      )}

      {overview.folders.length === 0 ? (
        <p className="px-5 py-10 text-center text-muted-foreground">{m.matrix_no_folders()}</p>
      ) : (
        <>
          <div className="sm:hidden">
            <MatrixCards
              overview={overview}
              live={live}
              devices={devices}
              draft={draft}
              onSet={set}
              onWhy={why}
            />
          </div>
          <MatrixTable
            overview={overview}
            live={live}
            devices={devices}
            draft={draft}
            onCycle={cycle}
            onWhy={why}
          />
        </>
      )}
      {/* Room for the bar fixed at the bottom on a phone, so it covers nothing. */}
      {changes.length > 0 && <div className="h-32 sm:hidden" />}
      <div className="flex items-center gap-2 bg-subtle px-5 py-3 text-xs text-muted-foreground">
        <Database className="size-3.5" aria-hidden="true" />
        {m.matrix_footer()}
      </div>
      <AskedWhy overview={overview} live={live} asked={asked} onClose={() => setAsked(undefined)} />
    </Card>
  );
}

/** "Why not 100 %?" for the cell whose label was clicked, if any. */
function AskedWhy({
  overview,
  live,
  asked,
  onClose,
}: {
  overview: Overview;
  live: Live | undefined;
  asked: { folderId: string; deviceId: string } | undefined;
  onClose: () => void;
}) {
  const folder = overview.folders.find((f) => f.id === asked?.folderId);
  const device = overview.devices.find((d) => d.id === asked?.deviceId);
  if (!folder || !device) return null;
  return (
    <WhyDialog
      folder={folder}
      device={device}
      devices={overview.devices}
      live={live}
      open
      onOpenChange={(open) => !open && onClose()}
    />
  );
}

/** "2 unsaved changes. …" with Discard and Apply. */
function DraftBar({
  changes,
  offline,
  onDiscard,
  onApply,
  applying,
}: {
  changes: number;
  offline: number;
  onDiscard: () => void;
  onApply: () => void;
  applying: boolean;
}) {
  return (
    // On a phone fixed at the bottom: the changed cell may be far down the list.
    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-info-border bg-info px-5 py-3 text-info-foreground max-sm:fixed max-sm:inset-x-0 max-sm:bottom-0 max-sm:z-30 max-sm:border-t max-sm:pb-[max(0.75rem,env(safe-area-inset-bottom))] max-sm:shadow-[0_-4px_12px_rgb(0_0_0/0.12)]">
      <div className="flex items-center gap-2.5">
        <span className="size-2 rounded-full bg-info-accent" />
        <span>
          <strong className="font-semibold">
            {byCount(changes, m.matrix_unsaved_one, () =>
              m.matrix_unsaved_other({ count: changes }),
            )}
          </strong>{" "}
          {offline === 0
            ? m.matrix_applies_now()
            : byCount(offline, m.matrix_offline_one, () =>
                m.matrix_offline_other({ count: offline }),
              )}
        </span>
      </div>
      <div className="flex gap-2">
        <Button variant="outline" size="sm" onClick={onDiscard}>
          {m.matrix_discard()}
        </Button>
        <Button size="sm" onClick={onApply} disabled={applying}>
          {m.matrix_apply()}
        </Button>
      </div>
    </div>
  );
}
