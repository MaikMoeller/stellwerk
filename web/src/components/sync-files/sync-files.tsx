import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { CircleCheck, Info } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import type { Device, Folder, Live, Why, WhyItem } from "../../api/types";
import { whyQuery } from "../../backend/queries";
import { errorMessage } from "../../lib/errors";
import { clockTime, nowSeconds } from "../../lib/format";
import { completion, formatCount } from "../../lib/live";
import { pathTree } from "../../lib/path-tree";
import { type SyncFile, searchFiles, signCounts, syncFiles } from "../../lib/sync-files";
import { type Action, allSynced, deviceNotes, doneText, isOwn, ownChanges } from "../../lib/why";
import { m } from "../../paraglide/messages.js";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import type { TreeContext } from "./context";
import { FileTree } from "./file-tree";
import { Legend, Summary } from "./sign";

type Props = { folder: Folder; device: Device; devices: readonly Device[]; live: Live | undefined };

function Breadcrumb({ folder }: { folder: Folder }) {
  return (
    <nav
      aria-label={m.folder_breadcrumb()}
      className="flex items-center gap-2 text-[13px] text-muted-foreground"
    >
      <Link to="/" className="hover:underline">
        {m.overview_title()}
      </Link>
      <span aria-hidden="true">/</span>
      <Link to="/folders/$folderId" params={{ folderId: folder.id }} className="hover:underline">
        {folder.label}
      </Link>
    </nav>
  );
}

function AllSynced() {
  return (
    <Card className="flex items-center justify-center gap-3 px-5 py-12 text-lg font-semibold">
      <CircleCheck className="size-6 text-ok" aria-hidden="true" />
      {m.files_all_synced()}
    </Card>
  );
}

/** Suche, Legende und Baum. */
function Files({ files, context }: { files: readonly SyncFile[]; context: TreeContext }) {
  const [search, setSearch] = useState("");
  const found = useMemo(() => searchFiles(files, search), [files, search]);
  const tree = useMemo(() => pathTree(found), [found]);
  return (
    <Card className="overflow-hidden">
      <div className="flex flex-col gap-3 border-b border-border px-3 py-3 sm:px-4">
        <Input
          type="search"
          aria-label={m.files_search()}
          placeholder={m.files_search()}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          className="sm:max-w-sm"
        />
        <Legend />
      </div>
      {found.length > 0 ? (
        <FileTree tree={tree} context={context} search={search.trim()} />
      ) : (
        <p className="px-4 py-6 text-muted-foreground">{m.files_no_match()}</p>
      )}
      {context.why.truncated && (
        <p className="border-t border-border bg-subtle px-4 py-2 text-xs text-muted-foreground">
          {m.files_listed({ count: formatCount(files.length) })}
        </p>
      )}
    </Card>
  );
}

/** Was für das ganze Gerät gilt, einmal als eine Zeile. */
function Notes({ notes }: { notes: readonly string[] }) {
  if (notes.length === 0) return null;
  return (
    <p className="flex items-center gap-2 text-[13px] text-muted-foreground">
      <Info className="size-4 shrink-0" aria-hidden="true" />
      {notes.join(" · ")}
    </p>
  );
}

// Die Zeile der Datei verschwindet; der Fokus geht zur Meldung und holt sie ins Bild. Außerhalb
// der Komponente, damit React ihn nur einmal ruft und nicht bei jedem Neuladen.
const focusOnce = (el: HTMLElement | null) => el?.focus();

function Done({ text }: { text: string }) {
  return (
    <p
      ref={focusOnce}
      role="status"
      tabIndex={-1}
      className="rounded-md border border-ok-border bg-ok-surface px-3 py-2 text-ok-foreground"
    >
      {text}
    </p>
  );
}

/** One change to a file: another key once the device changed the file again. */
const itemKey = ({ path, reason, device }: WhyItem) =>
  JSON.stringify([path, reason, device?.modified, device?.size, device?.deleted]);

/** Unter dem Kopf: was für das Gerät gilt, dann die Dateien oder „Alles synchron“. */
function Body({
  folder,
  device,
  devices,
  live,
  why,
  files,
}: Props & { why: Why; files: SyncFile[] }) {
  // What was done, and what it was done to: the device needs a moment, then these are gone from
  // the list. Changes that come later, also to the same file, are not settled by it.
  const [done, setDone] = useState<{ action: Action; items: readonly string[] }>();
  useEffect(() => {
    const listed = new Set(why.items.map(itemKey));
    setDone((now) => now && { ...now, items: now.items.filter((key) => listed.has(key)) });
  }, [why]);
  const own = live?.devices[device.id]?.folders[folder.id];
  const context: TreeContext = {
    why,
    folder,
    device,
    devices,
    ownChanges: ownChanges(why, live, folder.id, device.id),
    stopped: device.online && Boolean(own?.error),
    settled: (item) => done?.items.includes(itemKey(item)) ?? false,
    onDone: (action) => setDone({ action, items: why.items.filter(isOwn).map(itemKey) }),
  };
  return (
    <>
      <Notes notes={deviceNotes(why, device, own, nowSeconds())} />
      {done && <Done text={doneText(done.action, device.name)} />}
      {files.length > 0 ? (
        <Files files={files} context={context} />
      ) : (
        allSynced(why, device, own) && <AllSynced />
      )}
    </>
  );
}

/** Welche Dateien eines Ordners auf einem Gerät nicht synchron sind, als eigene Seite. */
export function SyncFiles(props: Props) {
  const { folder, device, live } = props;
  const query = useQuery(whyQuery(folder.id, device.id));
  const why = query.data;
  const onServer = live?.conflicts[folder.id];
  const files = useMemo(() => (why ? syncFiles(why, onServer ?? []) : []), [why, onServer]);
  const missing = completion(live, folder.id, device.id)?.needItems ?? 0;
  return (
    <>
      <Breadcrumb folder={folder} />
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
        <div className="flex min-w-0 flex-col gap-1">
          <h1 className="text-2xl font-semibold tracking-tight [overflow-wrap:anywhere]">
            {folder.label}
          </h1>
          <p className="text-muted-foreground">
            <span className="font-mono">{device.name}</span>
            {why && ` · ${m.files_as_of({ time: clockTime(query.dataUpdatedAt / 1000) })}`}
          </p>
        </div>
        {why && files.length > 0 && <Summary counts={signCounts(files, why, missing)} />}
      </div>
      {query.error && (
        <p role="alert" className="text-danger">
          {m.files_failed_to_load({ error: errorMessage(query.error) })}
        </p>
      )}
      {query.isPending && (
        <p role="status" className="text-muted-foreground">
          {m.files_loading({ device: device.name })}
        </p>
      )}
      {why && <Body {...props} why={why} files={files} />}
    </>
  );
}
