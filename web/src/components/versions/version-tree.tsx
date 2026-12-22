import { ChevronRight, File, Folder } from "lucide-react";
import type { FileVersions, VersionRef } from "../../api/types";
import { dateTime } from "../../lib/format";
import { byCount } from "../../lib/i18n";
import { formatBytes } from "../../lib/live";
import { filesIn } from "../../lib/path-tree";
import { cn } from "../../lib/utils";
import type { VersionDir } from "../../lib/version-tree";
import { m } from "../../paraglide/messages.js";
import { More, usePaged } from "../paged";
import { Button } from "../ui/button";
import { RestoreDialog } from "./restore-dialog";
import { VersionPreview } from "./version-preview";

/** Was jede Zeile des Baums braucht: Auswahl, Aufklappen und Wiederherstellen. */
export type TreeState = {
  folderId: string;
  selected: ReadonlySet<string>;
  select: (paths: string[], on: boolean) => void;
  isOpen: (key: string) => boolean;
  toggle: (key: string) => void;
  restore: (versions: VersionRef[]) => Promise<unknown>;
};

function Check({
  label,
  checked,
  mixed = false,
  onChange,
}: {
  label: string;
  checked: boolean;
  mixed?: boolean;
  onChange: (on: boolean) => void;
}) {
  return (
    <label className="grid size-8 shrink-0 cursor-pointer place-items-center pointer-coarse:size-11">
      <input
        type="checkbox"
        aria-label={label}
        className="size-4 cursor-pointer accent-primary"
        checked={checked}
        ref={(el) => {
          if (el) el.indeterminate = mixed;
        }}
        onChange={(e) => onChange(e.target.checked)}
      />
    </label>
  );
}

function Toggle({
  open,
  onClick,
  icon,
  children,
}: {
  open: boolean;
  onClick: () => void;
  icon: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      aria-expanded={open}
      onClick={onClick}
      className="flex min-h-8 min-w-0 cursor-pointer items-center gap-1.5 rounded-md pr-2 text-left hover:bg-muted pointer-coarse:min-h-11"
    >
      <ChevronRight
        className={cn(
          "size-4 shrink-0 text-muted-foreground transition-transform",
          open && "rotate-90",
        )}
        aria-hidden="true"
      />
      {icon}
      {children}
    </button>
  );
}

function VersionRow({
  file,
  version,
  state,
}: {
  file: FileVersions;
  version: VersionRef;
  state: TreeState;
}) {
  const date = dateTime(version.versionTime);
  const size = file.versions.find((v) => v.versionTime === version.versionTime)?.size ?? 0;
  return (
    <li className="flex flex-wrap items-center justify-between gap-2 py-1 pl-8 text-[13px]">
      <span>
        {date}
        <span className="text-muted-foreground"> · {formatBytes(size)}</span>
      </span>
      <span className="flex gap-1">
        <VersionPreview folderId={state.folderId} version={version} onRestore={state.restore} />
        <RestoreDialog
          trigger={
            <Button
              variant="outline"
              size="sm"
              aria-label={m.versions_restore_label({ path: file.path, date })}
            >
              {m.versions_restore()}
            </Button>
          }
          title={m.versions_restore_confirm({ path: file.path })}
          text={m.versions_restore_text({ date })}
          confirm={m.versions_restore()}
          onConfirm={() => state.restore([version])}
        />
      </span>
    </li>
  );
}

function FileRow({ file, state }: { file: FileVersions; state: TreeState }) {
  const open = state.isOpen(`file:${file.path}`);
  const count = file.versions.length;
  return (
    <li>
      <div className="flex flex-wrap items-center gap-x-1">
        <Check
          label={m.versions_select_label({ path: file.path })}
          checked={state.selected.has(file.path)}
          onChange={(on) => state.select([file.path], on)}
        />
        <Toggle
          open={open}
          onClick={() => state.toggle(`file:${file.path}`)}
          icon={<File className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />}
        >
          <span
            className={cn(
              "font-mono text-[13px] [overflow-wrap:anywhere]",
              file.deleted && "text-muted-foreground line-through",
            )}
          >
            {file.path.split("/").pop()}
          </span>
        </Toggle>
        {file.deleted && (
          <span className="rounded-full bg-danger-surface px-2 py-0.5 text-xs text-danger">
            {m.versions_deleted()}
          </span>
        )}
        <span className="ml-auto shrink-0 text-xs text-muted-foreground">
          {byCount(
            count,
            () => m.versions_count_one({ count }),
            () => m.versions_count_other({ count }),
          )}
        </span>
      </div>
      {open && (
        <ul>
          {file.versions.map((v) => (
            <VersionRow
              key={v.versionTime}
              file={file}
              version={{ path: file.path, versionTime: v.versionTime }}
              state={state}
            />
          ))}
        </ul>
      )}
    </li>
  );
}

function DirRow({ dir, state }: { dir: VersionDir; state: TreeState }) {
  const open = state.isOpen(`dir:${dir.path}`);
  const paths = filesIn(dir).map((f) => f.path);
  const chosen = paths.filter((p) => state.selected.has(p)).length;
  return (
    <li>
      <div className="flex flex-wrap items-center gap-x-1">
        <Check
          label={m.versions_select_dir_label({ path: dir.path })}
          checked={chosen === paths.length}
          mixed={chosen > 0 && chosen < paths.length}
          onChange={(on) => state.select(paths, on)}
        />
        <Toggle
          open={open}
          onClick={() => state.toggle(`dir:${dir.path}`)}
          icon={<Folder className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />}
        >
          <span className="font-mono text-[13px] font-medium [overflow-wrap:anywhere]">
            {dir.name}
          </span>
        </Toggle>
        <span className="ml-auto shrink-0 text-xs text-muted-foreground">
          {byCount(
            paths.length,
            () => m.versions_files_one({ count: paths.length }),
            () => m.versions_files_other({ count: paths.length }),
          )}
        </span>
      </div>
      {open && <Entries dir={dir} state={state} />}
    </li>
  );
}

/** So viele Verzeichnisse und so viele Dateien zeigt ein Verzeichnis auf einmal. */
const PAGE = 100;

/** Die Verzeichnisse und Dateien eines Verzeichnisses, eingerückt unter ihm. */
export function Entries({
  dir,
  state,
  root = false,
}: {
  dir: VersionDir;
  state: TreeState;
  root?: boolean;
}) {
  const { shown, next, more } = usePaged(PAGE, dir.dirs, dir.files);
  return (
    <ul className={cn(!root && "ml-4 border-l border-border pl-2")}>
      {dir.dirs.slice(0, shown).map((d) => (
        <DirRow key={d.path} dir={d} state={state} />
      ))}
      {dir.files.slice(0, shown).map((f) => (
        <FileRow key={f.path} file={f} state={state} />
      ))}
      {next > 0 && (
        <li className="pl-2">
          <More next={next} more={more} />
        </li>
      )}
    </ul>
  );
}
