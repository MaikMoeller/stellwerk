import { Link } from "@tanstack/react-router";
import { Clock, Smartphone } from "lucide-react";
import { memo } from "react";
import { type Cell, explainable } from "../lib/cell";
import { type CellMode, cellName } from "../lib/matrix";
import { appFolderType } from "../lib/phones";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { ModeMenu } from "./mode-menu";

// One cell of the matrix: the mode as a button with the four modes in a menu, and a label on top that leads
// to the files not in sync when the device is below 100 % or keeps changes of its own.

export const CELL_STYLE: Record<CellMode, string> = {
  sendReceive: "border-primary bg-primary text-primary-foreground",
  sendOnly: "border-secondary bg-secondary text-secondary-foreground",
  receiveOnly: "border-border-strong bg-background text-foreground",
  off: "border-dashed border-border-strong bg-transparent text-muted-foreground",
};

/** The small label on a cell; progress and local changes lead to the files. */
const BADGE =
  "absolute -top-2 -right-1.5 inline-flex items-center gap-0.5 rounded-full border border-info-border bg-background px-1.5 text-[10px] font-medium text-info-foreground tabular-nums dark:text-info-accent";

/** One folder on one device: its mode, a ring when changed, progress or "waiting". */
export const MatrixCell = memo(function MatrixCell({
  folderId,
  folder,
  cell,
  onSet,
}: {
  folderId: string;
  folder: string;
  cell: Cell;
  onSet: (folderId: string, deviceId: string, mode: CellMode) => void;
}) {
  const { mode, changed, waiting, invited, badge, device, managed } = cell;
  // On a phone the mode is what to set in the app; Stellwerk can't set it there.
  const named = cellName(folder, device, mode, badge);
  const label = managed || mode === "off" ? named : `${named} · ${appFolderType(mode)}`;
  const files = explainable(cell);
  return (
    <td className="border-l border-muted p-2">
      <div className="relative">
        <ModeMenu
          mode={mode}
          label={label}
          onSet={(next) => onSet(folderId, cell.deviceId, next)}
          className={cn(
            "flex h-9 w-full cursor-pointer items-center justify-center gap-1.5 rounded-md border text-[13px] font-medium transition-transform hover:-translate-y-px pointer-coarse:h-11 motion-reduce:transition-none motion-reduce:hover:translate-y-0",
            CELL_STYLE[mode],
            changed && "ring-2 ring-info-accent ring-offset-2 ring-offset-background",
          )}
        />
        {files && (
          <Link
            to="/folders/$folderId/devices/$deviceId"
            params={{ folderId, deviceId: cell.deviceId }}
            aria-label={m.files_open_badge({
              badge: badge ?? "",
              folder,
              device,
            })}
            title={m.files_open({ folder, device })}
            className={cn(
              BADGE,
              // A finger needs more than the small label: the hit area reaches past it, but not past
              // the cell, or the last column gives the table a scrollbar.
              "after:absolute after:-inset-y-3 after:-right-0.5 after:-left-1 hover:bg-info",
              cell.keeps &&
                "border-warn-border bg-warn text-warn-foreground hover:bg-warn/70 dark:text-warn-foreground",
            )}
          >
            {badge}
          </Link>
        )}
        {badge && !files && (
          <span className={BADGE}>
            {waiting && <Clock className="size-2.5" strokeWidth={2.6} aria-hidden="true" />}
            {invited && <Smartphone className="size-2.5" strokeWidth={2.6} aria-hidden="true" />}
            {badge}
          </span>
        )}
      </div>
    </td>
  );
});
