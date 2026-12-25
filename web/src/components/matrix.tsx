import { Check, Database } from "lucide-react";
import { useState } from "react";
import type { Live, Overview } from "../api/types";
import { draftSummary } from "../lib/draft-summary";
import { errorMessage } from "../lib/errors";
import { byCount } from "../lib/i18n";
import {
  type CellMode,
  draftChanges,
  matrixDevices,
  modeLabel,
  newShares,
  offlineChanges,
} from "../lib/matrix";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { FolderSearch, useFolderSearch } from "./folder-search";
import { MatrixCards } from "./matrix-cards";
import { CELL_STYLE, ModeIcon } from "./matrix-cell";
import { MatrixTable } from "./matrix-table";
import { NewSharePaths } from "./new-share-paths";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { useMatrixDraft } from "./use-matrix-draft";
import { useWide } from "./use-wide";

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

/** What to say once `count` changes are saved, `waiting` of them for offline devices. */
function appliedText(count: number, waiting: number): string {
  const now = count - waiting;
  return waiting === 0
    ? m.matrix_applied_all()
    : byCount(
        waiting,
        () => m.matrix_applied_waiting_one({ now }),
        () => m.matrix_applied_waiting_other({ now, waiting }),
      );
}

/** Tells the matrix how high the draft in front of it is: what gets the keyboard focus stops above it. */
function keepFocusAbove(panel: HTMLElement | null) {
  const matrix = panel?.parentElement;
  if (!panel || !matrix) return;
  const measure = () => matrix.style.setProperty("--draft-height", `${panel.offsetHeight}px`);
  const observer = new ResizeObserver(measure);
  observer.observe(panel);
  return () => {
    observer.disconnect();
    matrix.style.removeProperty("--draft-height");
  };
}

/** Folders × devices. Changes collect in a draft; "Anwenden" sends it as one revision. */
export function Matrix({ overview, live }: { overview: Overview; live: Live | undefined }) {
  const [toast, setToast] = useState("");
  const wide = useWide();
  const draft = useMatrixDraft(overview, setToast);
  const { cells, paths, sending } = draft;
  const devices = matrixDevices(overview);
  const changes = draftChanges(overview, cells, paths);
  const added = newShares(overview, cells);
  const offline = offlineChanges(overview, cells);
  const { folders, ...search } = useFolderSearch(overview, live);
  const set = (folderId: string, deviceId: string, mode: CellMode) => {
    setToast("");
    draft.setMode(folderId, deviceId, mode);
  };

  return (
    <Card
      aria-labelledby="matrix-title"
      className="overflow-clip [&_:is(table,ul)_:focus-visible]:scroll-mb-(--draft-height)"
    >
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

      {draft.error && (
        <p className="border-b border-border bg-danger-surface px-5 py-3 text-danger">
          {errorMessage(draft.error)}
        </p>
      )}
      {toast && changes.length === 0 && (
        <div className="flex items-center gap-2.5 border-b border-ok-border bg-ok-surface px-5 py-3 text-ok-foreground">
          <Check className="size-4" strokeWidth={2.4} aria-hidden="true" />
          <span>{toast}</span>
        </div>
      )}

      {search.searchable && (
        <div className="border-b border-border px-5 py-3">
          <FolderSearch filter={search.filter} onFilter={search.setFilter} />
        </div>
      )}
      {folders.length === 0 ? (
        <p className="px-5 py-10 text-center text-muted-foreground">
          {overview.folders.length === 0 ? m.matrix_no_folders() : m.folders_none_found()}
        </p>
      ) : wide ? (
        <MatrixTable
          overview={overview}
          live={live}
          folders={folders}
          devices={devices}
          draft={cells}
          onSet={set}
        />
      ) : (
        <MatrixCards
          overview={overview}
          live={live}
          folders={folders}
          devices={devices}
          draft={cells}
          onSet={set}
        />
      )}
      {changes.length > 0 && (
        // Always in sight while the matrix is, as the changed cell may be far from its end.
        <div
          ref={keepFocusAbove}
          className="sticky bottom-0 z-30 border-t border-info-border bg-background shadow-[0_-4px_12px_rgb(0_0_0/0.12)]"
        >
          <div className="max-h-[30dvh] overflow-y-auto">
            <Summary lines={draftSummary(overview, live, changes)} />
            {added.length > 0 && (
              <NewSharePaths
                shares={added}
                folders={overview.folders}
                devices={devices}
                paths={paths}
                sending={sending}
                onChange={draft.setPath}
              />
            )}
          </div>
          <DraftBar
            changes={changes.length}
            offline={offline}
            onDiscard={draft.discard}
            onApply={() => draft.apply(changes, appliedText(changes.length, offline))}
            applying={sending !== undefined}
          />
        </div>
      )}
      <div className="flex items-center gap-2 bg-subtle px-5 py-3 text-xs text-muted-foreground">
        <Database className="size-3.5 shrink-0" aria-hidden="true" />
        {m.matrix_footer()}
      </div>
    </Card>
  );
}

/** What the draft will do, one line per change. */
function Summary({ lines }: { lines: readonly { key: string; text: string }[] }) {
  return (
    <ul
      aria-label={m.draft_title()}
      className="flex flex-col gap-1 border-b border-border px-5 py-3 text-[13px]"
    >
      {lines.map(({ key, text }) => (
        <li key={key} className="wrap-anywhere">
          {text}
        </li>
      ))}
    </ul>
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
    <div className="flex flex-wrap items-center justify-between gap-3 border-b border-info-border bg-info px-5 py-3 text-info-foreground max-sm:pb-[max(0.75rem,env(safe-area-inset-bottom))]">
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
