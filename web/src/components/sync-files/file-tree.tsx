import { ChevronRight, File, Folder as FolderIcon } from "lucide-react";
import { Fragment, type ReactNode, useMemo, useState } from "react";
import { formatBytes, formatCount } from "../../lib/live";
import { filesIn, type PathDir } from "../../lib/path-tree";
import { dirSign, openAtFirst, pressingFirst, type SyncFile } from "../../lib/sync-files";
import { cn } from "../../lib/utils";
import { fileName } from "../../lib/why";
import { m } from "../../paraglide/messages.js";
import { More, usePaged } from "../paged";
import type { TreeContext } from "./context";
import { FileDetails } from "./file-details";
import { SignCell } from "./sign";

type Open = {
  isOpen: (key: string, standard: boolean) => boolean;
  /** Ob ein Verzeichnis offen ist, solange es niemand auf- oder zuklappt. */
  startsOpen: (dir: PathDir<SyncFile>) => boolean;
  toggle: (key: string, open: boolean) => void;
};

/** So viele Verzeichnisse und so viele Dateien zeigt ein Verzeichnis auf einmal. */
const PAGE = 100;

/** Einrückung je Ebene, auf dem Handy enger. */
const indent = (depth: number) => ({ "--depth": depth }) as React.CSSProperties;
const INDENT = "pl-[calc(0.5rem+var(--depth)*0.75rem)] sm:pl-[calc(0.75rem+var(--depth)*1.25rem)]";

/** Ein langer Pfad bricht zuerst nach einem Schrägstrich um. */
const breakable = (path: string) =>
  path.split("/").map((part, i, parts) => (
    // Der Anfang des Pfads ist eindeutig, ein Name allein nicht (`a/a`).
    <Fragment key={parts.slice(0, i + 1).join("/")}>
      {i > 0 && (
        <>
          /<wbr />
        </>
      )}
      {part}
    </Fragment>
  ));

function NameCell({
  depth,
  open,
  onToggle,
  icon,
  name,
  note,
}: {
  depth: number;
  open: boolean;
  onToggle: () => void;
  icon: ReactNode;
  name: string;
  note: string;
}) {
  return (
    <th scope="row" className="p-0 font-normal">
      <button
        type="button"
        aria-expanded={open}
        onClick={onToggle}
        style={indent(depth)}
        className={cn(
          INDENT,
          "flex min-h-9 w-full cursor-pointer items-center gap-1.5 py-1 pr-2 text-left -outline-offset-2 pointer-coarse:min-h-11",
        )}
      >
        <ChevronRight
          className={cn(
            "size-4 shrink-0 text-muted-foreground transition-transform motion-reduce:transition-none",
            open && "rotate-90",
          )}
          aria-hidden="true"
        />
        {icon}
        <span className="flex min-w-0 flex-wrap items-baseline gap-x-2">
          <span className="font-mono text-[13px] [overflow-wrap:anywhere]">{breakable(name)}</span>
          <span className="text-xs whitespace-nowrap text-muted-foreground tabular-nums">
            {note}
          </span>
        </span>
      </button>
    </th>
  );
}

const ROW = "border-t border-muted hover:bg-subtle";
const ICON = "size-4 shrink-0 text-muted-foreground";

function FileRow({
  file,
  depth,
  rows,
  context,
}: {
  file: SyncFile;
  depth: number;
  rows: Open;
  context: TreeContext;
}) {
  const key = `file:${file.path}`;
  const open = rows.isOpen(key, false);
  return (
    <>
      <tr className={ROW}>
        <NameCell
          depth={depth}
          open={open}
          onToggle={() => rows.toggle(key, !open)}
          icon={<File className={ICON} aria-hidden="true" />}
          name={fileName(file.path)}
          note={formatBytes(file.size)}
        />
        <SignCell sign={file.server} />
        <SignCell sign={file.device} />
      </tr>
      {open && (
        <tr className="border-t border-dashed border-border bg-subtle">
          <td colSpan={3} className="px-3 py-3 sm:pl-11">
            <FileDetails file={file} context={context} />
          </td>
        </tr>
      )}
    </>
  );
}

type RowsProps = { dir: PathDir<SyncFile>; depth: number; rows: Open; context: TreeContext };

function DirRow({ dir, depth, rows, context, search }: RowsProps & { search: string }) {
  // Je Suche eigene Schlüssel: Was vorher zugeklappt wurde, verdeckt sonst die Treffer darin.
  const key = `dir:${search}:${dir.path}`;
  const open = rows.isOpen(key, rows.startsOpen(dir));
  const inside = filesIn(dir);
  const [server, device] = [dirSign(inside, "server"), dirSign(inside, "device")];
  return (
    <>
      <tr className={ROW}>
        <NameCell
          depth={depth}
          open={open}
          onToggle={() => rows.toggle(key, !open)}
          icon={<FolderIcon className={ICON} aria-hidden="true" />}
          name={dir.name}
          note={formatCount(inside.length)}
        />
        <SignCell sign={server?.sign} count={server?.count} />
        <SignCell sign={device?.sign} count={device?.count} />
      </tr>
      {open && (
        <DirContent dir={dir} depth={depth + 1} rows={rows} context={context} search={search} />
      )}
    </>
  );
}

/** Die Verzeichnisse, dann die Dateien eines Verzeichnisses, je die auffälligen zuerst. */
function DirContent({ dir, depth, rows, context, search }: RowsProps & { search: string }) {
  const { shown, next, more } = usePaged(PAGE, dir.dirs, dir.files);
  const { dirs, files } = useMemo(() => pressingFirst(dir), [dir]);
  return (
    <>
      {dirs.slice(0, shown).map((d) => (
        <DirRow key={d.path} dir={d} depth={depth} rows={rows} context={context} search={search} />
      ))}
      {files.slice(0, shown).map((file) => (
        <FileRow key={file.path} file={file} depth={depth} rows={rows} context={context} />
      ))}
      {next > 0 && (
        <tr className="border-t border-muted">
          <td colSpan={3} className={INDENT} style={indent(depth)}>
            <More next={next} more={more} />
          </td>
        </tr>
      )}
    </>
  );
}

/** Der Baum als Tabelle mit fester Kopfzeile; sie scrollt in ihrem eigenen Rahmen. */
export function FileTree({
  tree,
  context,
  search,
}: {
  tree: PathDir<SyncFile>;
  context: TreeContext;
  search: string;
}) {
  const [chosen, setChosen] = useState<ReadonlyMap<string, boolean>>(new Map());
  const startsOpen = useMemo(() => openAtFirst(tree, search), [tree, search]);
  const rows: Open = {
    startsOpen,
    isOpen: (key, standard) => chosen.get(key) ?? standard,
    toggle: (key, open) => setChosen(new Map(chosen).set(key, open)),
  };
  const head = "sticky top-0 z-10 bg-subtle py-2 text-xs font-medium text-muted-foreground";
  return (
    <div className="max-h-[75dvh] overflow-auto">
      <table
        aria-label={m.files_table()}
        className="w-full min-w-[18rem] table-fixed border-collapse text-left"
      >
        <colgroup>
          <col />
          <col className="w-16 sm:w-24" />
          <col className="w-24 sm:w-36" />
        </colgroup>
        <thead>
          <tr>
            <th scope="col" className={cn(head, "px-3")}>
              {m.files_column_name()}
            </th>
            <th scope="col" className={cn(head, "px-1 text-center")}>
              {m.server()}
            </th>
            <th
              scope="col"
              title={context.device.name}
              className={cn(head, "truncate px-1 text-center font-mono")}
            >
              {context.device.name}
            </th>
          </tr>
        </thead>
        <tbody>
          <DirContent dir={tree} depth={0} rows={rows} context={context} search={search} />
        </tbody>
      </table>
    </div>
  );
}
