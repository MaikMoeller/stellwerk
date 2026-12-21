import { useQueryClient } from "@tanstack/react-query";
import { Search } from "lucide-react";
import { type RefObject, useState } from "react";
import type { FileVersions, Folder, VersionRef } from "../../api/types";
import { api } from "../../backend";
import { eventsQuery } from "../../backend/queries";
import { dateTime } from "../../lib/format";
import { byCount } from "../../lib/i18n";
import { newest, oldestVersion } from "../../lib/version-tree";
import { keepDays } from "../../lib/versioning";
import { m } from "../../paraglide/messages.js";
import { keepLabel } from "../folder-versioning";
import { Button } from "../ui/button";
import { RestoreDialog } from "./restore-dialog";

/** Welche Dateien ausgewählt sind, nach Pfad. */
export function useSelection() {
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const select = (paths: string[], on: boolean) =>
    setSelected((now) => {
      const next = new Set(now);
      for (const path of paths) {
        if (on) next.add(path);
        else next.delete(path);
      }
      return next;
    });
  return { selected, select, clear: () => setSelected(new Set()) };
}

const restoredText = (versions: VersionRef[]) => {
  const count = versions.length;
  const [only] = versions;
  if (count === 1 && only) return m.versions_restored({ path: only.path });
  return byCount(
    count,
    () => m.versions_restored_many_one({ count }),
    () => m.versions_restored_many_other({ count }),
  );
};

/** Wiederherstellen, danach Liste und Aktivität neu laden; `done` sagt, was geklappt hat. */
export function useRestore(folderId: string, onRestored: () => void) {
  const queryClient = useQueryClient();
  const [done, setDone] = useState("");
  const reload = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: ["versions", folderId] }),
      queryClient.invalidateQueries({ queryKey: eventsQuery.queryKey }),
    ]);
  const restore = async (chosen: VersionRef[]) => {
    try {
      await api.restoreVersions(folderId, chosen);
      setDone(restoredText(chosen));
      onRestored();
    } finally {
      // Auch nach einem Fehler: Syncthing kann einen Teil schon zurückgelegt haben.
      await reload();
    }
  };
  return { restore, done };
}

/** Wozu die Versionen da sind und wie weit sie zurückreichen. */
export function VersionsIntro({ folder, files }: { folder: Folder; files: FileVersions[] }) {
  const keep = keepDays(folder.versioning);
  const oldest = oldestVersion(files);
  const reach =
    keep === 0
      ? ""
      : oldest
        ? m.versions_reach({ keep: keepLabel(keep), date: dateTime(oldest) })
        : m.versions_reach_empty({ keep: keepLabel(keep) });
  return (
    <p className="text-[13px] text-muted-foreground">
      {m.versions_explained()} {reach}
    </p>
  );
}

export function VersionsFilter({
  search,
  onSearch,
  onlyDeleted,
  onOnlyDeleted,
}: {
  search: string;
  onSearch: (search: string) => void;
  onlyDeleted: boolean;
  onOnlyDeleted: (on: boolean) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-3">
      <label className="relative flex min-w-60 flex-1 items-center">
        <span className="sr-only">{m.versions_search_label()}</span>
        <Search
          className="pointer-events-none absolute left-3 size-4 text-muted-foreground"
          aria-hidden="true"
        />
        <input
          type="search"
          placeholder={m.versions_search()}
          value={search}
          onChange={(e) => onSearch(e.target.value)}
          className="h-9 w-full rounded-md border border-border-strong bg-background pr-3 pl-9 pointer-coarse:h-11 pointer-coarse:text-base"
        />
      </label>
      <label className="flex min-h-9 cursor-pointer items-center gap-2 text-sm pointer-coarse:min-h-11">
        <input
          type="checkbox"
          className="size-4 cursor-pointer accent-primary"
          checked={onlyDeleted}
          onChange={(e) => onOnlyDeleted(e.target.checked)}
        />
        {m.versions_only_deleted()}
      </label>
    </div>
  );
}

/** Wie viele Pfade der Dialog nennt; den Rest fasst er zusammen. */
const LISTED = 8;

const countText = (
  count: number,
  one: (p: { count: number }) => string,
  other: (p: { count: number }) => string,
) =>
  byCount(
    count,
    () => one({ count }),
    () => other({ count }),
  );

/** Was das Wiederherstellen der Auswahl tut: gelöschte kommen zurück, vorhandene gehen zurück. */
function SelectionSummary({ files }: { files: FileVersions[] }) {
  const deleted = files.filter((f) => f.deleted).length;
  const changed = files.length - deleted;
  return (
    <div className="flex flex-col gap-2 text-sm">
      {deleted > 0 && (
        <p>
          {countText(deleted, m.versions_restore_deleted_one, m.versions_restore_deleted_other)}
        </p>
      )}
      {changed > 0 && (
        <p className="font-medium text-warn-foreground">
          {countText(changed, m.versions_restore_changed_one, m.versions_restore_changed_other)}
        </p>
      )}
      <ul className="flex flex-col gap-0.5 rounded-md bg-subtle p-2 font-mono text-xs">
        {files.slice(0, LISTED).map((f) => (
          <li key={f.path} className="[overflow-wrap:anywhere]">
            {f.path}
            {f.deleted && <span className="text-muted-foreground"> · {m.versions_deleted()}</span>}
          </li>
        ))}
        {files.length > LISTED && (
          <li className="text-muted-foreground">
            {m.versions_more({ count: files.length - LISTED })}
          </li>
        )}
      </ul>
    </div>
  );
}

/** Unten am Baum, solange etwas ausgewählt ist: alle Ausgewählten auf einmal zurück. */
export function SelectionBar({
  files,
  onClear,
  restore,
  returnFocus,
}: {
  files: FileVersions[];
  onClear: () => void;
  restore: (versions: VersionRef[]) => Promise<unknown>;
  returnFocus: RefObject<HTMLElement | null>;
}) {
  const count = files.length;
  const chosen = files.flatMap((f) => newest(f) ?? []);
  return (
    <div className="sticky bottom-3 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-border bg-card px-4 py-3 shadow-lg">
      <span className="text-sm font-medium">
        {countText(count, m.versions_selected_one, m.versions_selected_other)}
      </span>
      <span className="flex flex-wrap gap-2">
        <Button variant="ghost" onClick={onClear}>
          {m.versions_selection_clear()}
        </Button>
        <RestoreDialog
          trigger={<Button>{m.versions_restore_selected()}</Button>}
          title={countText(
            count,
            m.versions_restore_selected_title_one,
            m.versions_restore_selected_title_other,
          )}
          text={m.versions_restore_selected_text()}
          confirm={m.versions_restore_selected()}
          onConfirm={() => restore(chosen)}
          returnFocus={returnFocus}
        >
          <SelectionSummary files={files} />
        </RestoreDialog>
      </span>
    </div>
  );
}
