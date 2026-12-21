import { ArrowDown, ArrowUp, ArrowUpDown, Clock } from "lucide-react";
import type { Device, Folder, Live, Overview } from "../api/types";
import { keepsOwn, syncProgress } from "../lib/live";
import {
  type CellMode,
  cellKey,
  cellMode,
  cellName,
  type Draft,
  isWaiting,
  modeLabel,
} from "../lib/matrix";
import { cn } from "../lib/utils";
import { hasReason } from "../lib/why";
import { m } from "../paraglide/messages.js";

// One cell of the matrix: the mode as a button that cycles it, and a label on top that opens
// "why" when the device is below 100 % or keeps changes of its own.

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

/** The small label on a cell; progress and local changes open "why". */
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
  onWhy,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
  device: Device;
  draft: Draft;
  onCycle: () => void;
  onWhy: () => void;
}) {
  const mode = cellMode(overview, draft, folder.id, device.id);
  const changed = draft.has(cellKey(folder.id, device.id));
  const waiting = !changed && mode !== "off" && isWaiting(device, overview.revision);
  const done = syncProgress(live, folder.id, device.id);
  const percent = done?.percent ?? 100;
  const settled = !changed && !waiting && mode !== "off" && device.online;
  const progress = settled && percent < 100 ? Math.floor(percent) : undefined;
  // Changes of its own stay until someone decides, so they show while the device is offline
  // too, as it last reported them.
  const own =
    progress === undefined &&
    !changed &&
    !waiting &&
    mode !== "off" &&
    (keepsOwn(live, folder.id, device.id) || (settled && hasReason(100, done?.localChanges ?? 0)));
  const badge =
    progress !== undefined
      ? m.matrix_progress({ percent: progress })
      : own
        ? m.matrix_local_changes()
        : waiting
          ? m.matrix_waiting()
          : undefined;
  const label = cellName(folder.label, device.name, mode, badge);
  return (
    <td className="border-l border-muted p-2">
      <div className="relative">
        <button
          type="button"
          aria-label={label}
          title={label}
          onClick={onCycle}
          className={cn(
            "flex h-9 w-full cursor-pointer items-center justify-center gap-1.5 rounded-md border text-[13px] font-medium transition-transform hover:-translate-y-px",
            CELL_STYLE[mode],
            changed && "ring-2 ring-info-accent ring-offset-2 ring-offset-background",
          )}
        >
          <ModeIcon mode={mode} />
          <span>{modeLabel(mode)}</span>
        </button>
        {(progress !== undefined || own) && (
          <button
            type="button"
            onClick={onWhy}
            aria-label={m.why_open_badge({
              badge: badge ?? "",
              folder: folder.label,
              device: device.name,
            })}
            title={m.why_open({ folder: folder.label, device: device.name })}
            className={cn(
              BADGE,
              "cursor-pointer hover:bg-info",
              keepsOwn(live, folder.id, device.id) &&
                "border-warn-border bg-warn text-warn-foreground hover:bg-warn/70 dark:text-warn-foreground",
            )}
          >
            {badge}
          </button>
        )}
        {waiting && (
          <span className={BADGE}>
            <Clock className="size-2.5" strokeWidth={2.6} aria-hidden="true" />
            {m.matrix_waiting()}
          </span>
        )}
      </div>
    </td>
  );
}
