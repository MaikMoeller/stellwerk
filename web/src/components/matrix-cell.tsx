import { Link } from "@tanstack/react-router";
import { ArrowDown, ArrowUp, ArrowUpDown, Clock, Smartphone } from "lucide-react";
import type { Device, Folder, Live, Overview } from "../api/types";
import { cellState, explainable } from "../lib/cell";
import { type CellMode, cellName, type Draft, modeLabel } from "../lib/matrix";
import { appFolderType } from "../lib/phones";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";

// One cell of the matrix: the mode as a button that cycles it, and a label on top that leads
// to the files not in sync when the device is below 100 % or keeps changes of its own.

const MODE_ICON = { sendReceive: ArrowUpDown, sendOnly: ArrowUp, receiveOnly: ArrowDown };

export const CELL_STYLE: Record<CellMode, string> = {
  sendReceive: "border-primary bg-primary text-primary-foreground",
  sendOnly: "border-secondary bg-secondary text-secondary-foreground",
  receiveOnly: "border-border-strong bg-background text-foreground",
  off: "border-dashed border-border-strong bg-transparent text-muted-foreground",
};

export function ModeIcon({ mode }: { mode: CellMode }) {
  if (mode === "off") return null;
  const Icon = MODE_ICON[mode];
  return <Icon className="size-3.5" strokeWidth={2.4} aria-hidden="true" />;
}

/** The small label on a cell; progress and local changes lead to the files. */
const BADGE =
  "absolute -top-2 -right-1.5 inline-flex items-center gap-0.5 rounded-full border border-info-border bg-background px-1.5 text-[10px] font-medium text-info-foreground tabular-nums dark:text-info-accent";

/** One folder on one device: its mode, a ring when changed, progress or "waiting". */
export function MatrixCell({
  overview,
  live,
  folder,
  device,
  draft,
  onCycle,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
  device: Device;
  draft: Draft;
  onCycle: () => void;
}) {
  const state = cellState(overview, live, draft, folder, device);
  const { mode, changed, waiting, invited, badge } = state;
  // On a phone the mode is what to set in the app; Stellwerk can't set it there.
  const named = cellName(folder.label, device.name, mode, badge);
  const label = device.managed || mode === "off" ? named : `${named} · ${appFolderType(mode)}`;
  return (
    <td className="border-l border-muted p-2">
      <div className="relative">
        <button
          type="button"
          aria-label={label}
          title={label}
          onClick={onCycle}
          className={cn(
            "flex h-9 w-full cursor-pointer items-center justify-center gap-1.5 rounded-md border text-[13px] font-medium transition-transform hover:-translate-y-px pointer-coarse:h-11 motion-reduce:transition-none motion-reduce:hover:translate-y-0",
            CELL_STYLE[mode],
            changed && "ring-2 ring-info-accent ring-offset-2 ring-offset-background",
          )}
        >
          <ModeIcon mode={mode} />
          <span>{modeLabel(mode)}</span>
        </button>
        {explainable(state) && (
          <Link
            to="/folders/$folderId/devices/$deviceId"
            params={{ folderId: folder.id, deviceId: device.id }}
            aria-label={m.files_open_badge({
              badge: badge ?? "",
              folder: folder.label,
              device: device.name,
            })}
            title={m.files_open({ folder: folder.label, device: device.name })}
            className={cn(
              BADGE,
              // A finger needs more than the small label: the hit area reaches past it, but not past
              // the cell, or the last column gives the table a scrollbar.
              "after:absolute after:-inset-y-3 after:-right-0.5 after:-left-1 hover:bg-info",
              state.keeps &&
                "border-warn-border bg-warn text-warn-foreground hover:bg-warn/70 dark:text-warn-foreground",
            )}
          >
            {badge}
          </Link>
        )}
        {waiting && (
          <span className={BADGE}>
            <Clock className="size-2.5" strokeWidth={2.6} aria-hidden="true" />
            {m.matrix_waiting()}
          </span>
        )}
        {invited && (
          <span className={BADGE}>
            <Smartphone className="size-2.5" strokeWidth={2.6} aria-hidden="true" />
            {m.matrix_invited()}
          </span>
        )}
      </div>
    </td>
  );
}
