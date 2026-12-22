import { useQuery } from "@tanstack/react-query";
import { useMemo, useRef, useState } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { filterVersions, versionTree } from "../lib/version-tree";
import { m } from "../paraglide/messages.js";
import { LoadState } from "./load-state";
import { Card } from "./ui/card";
import { Entries, type TreeState } from "./versions/version-tree";
import {
  SelectionBar,
  useRestore,
  useSelection,
  VersionsFilter,
  VersionsIntro,
} from "./versions/versions-parts";

/** Bis zu so vielen Dateien sind alle Verzeichnisse offen; darüber klappt man sie selbst auf. */
const OPEN_DIRS_UP_TO = 20;
/** Dasselbe für die Treffer einer Suche. */
const OPEN_HITS_UP_TO = 200;
/** Bis zu so vielen Treffern einer Suche zeigt jede Datei gleich ihre Versionen. */
const OPEN_FILES_UP_TO = 5;

/** Welche Zeilen offen sind: was man selbst auf- oder zugeklappt hat, sonst ein Standard je Art. */
function useOpenRows(dirsOpen: boolean, filesOpen: boolean) {
  const [chosen, setChosen] = useState<ReadonlyMap<string, boolean>>(new Map());
  const isOpen = (key: string) =>
    chosen.get(key) ?? (key.startsWith("dir:") ? dirsOpen : filesOpen);
  const toggle = (key: string) => setChosen(new Map(chosen).set(key, !isOpen(key)));
  return { isOpen, toggle };
}

/** Versionen auf dem Server als Baum; gelöschte Dateien markiert, mehrere auf einmal zurück. */
export function VersionsList({ folder }: { folder: Folder }) {
  const [search, setSearch] = useState("");
  const [onlyDeleted, setOnlyDeleted] = useState(false);
  const selection = useSelection();
  const { restore, done } = useRestore(folder.id, selection.clear);
  const versions = useQuery({
    queryKey: ["versions", folder.id],
    queryFn: () => api.versions(folder.id),
  });
  const all = versions.data ?? [];
  const shown = useMemo(
    () => filterVersions(versions.data ?? [], search, onlyDeleted),
    [versions.data, search, onlyDeleted],
  );
  const tree = useMemo(() => versionTree(shown), [shown]);
  const filtering = search.trim() !== "" || onlyDeleted;
  const rows = useOpenRows(
    shown.length <= (filtering ? OPEN_HITS_UP_TO : OPEN_DIRS_UP_TO),
    filtering && shown.length <= OPEN_FILES_UP_TO,
  );
  const state: TreeState = { folderId: folder.id, ...selection, ...rows, restore };
  const chosen = all.filter((f) => selection.selected.has(f.path));
  const status = useRef<HTMLParagraphElement>(null);

  return (
    <div className="flex flex-col gap-4">
      <VersionsIntro folder={folder} files={all} />
      <VersionsFilter
        search={search}
        // Was ausgewählt ist, soll man sehen: Ein anderer Filter fängt neu an.
        onSearch={(text) => {
          setSearch(text);
          selection.clear();
        }}
        onlyDeleted={onlyDeleted}
        onOnlyDeleted={(on) => {
          setOnlyDeleted(on);
          selection.clear();
        }}
      />
      {done && (
        <p
          ref={status}
          role="status"
          tabIndex={-1}
          className="rounded-md border border-ok-border bg-ok-surface px-3 py-2 text-ok-foreground"
        >
          {done}
        </p>
      )}
      {!versions.data && <LoadState error={versions.error} />}
      {versions.data && shown.length === 0 && (
        <p className="text-muted-foreground">
          {filtering ? m.versions_none_search() : m.versions_none()}
        </p>
      )}
      {shown.length > 0 && (
        <Card className="px-3 py-2">
          <Entries dir={tree} state={state} root />
        </Card>
      )}
      {chosen.length > 0 && (
        <SelectionBar
          files={chosen}
          onClear={selection.clear}
          restore={restore}
          returnFocus={status}
        />
      )}
    </div>
  );
}
