import { useQuery } from "@tanstack/react-query";
import { createFileRoute, Link } from "@tanstack/react-router";
import { ChevronRight, Folder as FolderIcon } from "lucide-react";
import type { Folder, Live, Overview } from "../../../api/types";
import { overviewQuery, statusQuery } from "../../../backend/queries";
import { FolderSearch, useFolderSearch } from "../../../components/folder-search";
import { PageHeader } from "../../../components/layout";
import { LeftoversCard } from "../../../components/leftovers-card";
import { LoadState, StatusError } from "../../../components/load-state";
import { NewFolderDialog } from "../../../components/new-folder-dialog";
import { Badge, Card } from "../../../components/ui/card";
import { byCount } from "../../../lib/i18n";
import { folderBadge, folderSize, holders } from "../../../lib/live";
import { m } from "../../../paraglide/messages.js";

export const Route = createFileRoute("/_app/folders/")({ component: Folders });

function Folders() {
  const { data: overview, error } = useQuery(overviewQuery);
  const { data: live, error: liveError } = useQuery(statusQuery);
  return (
    <>
      <PageHeader
        title={m.folders_title()}
        description={m.folders_description()}
        actions={<NewFolderDialog />}
      />
      {overview && <StatusError live={live} error={liveError} />}
      {overview ? <FolderList overview={overview} live={live} /> : <LoadState error={error} />}
      <LeftoversCard />
    </>
  );
}

function FolderList({ overview, live }: { overview: Overview; live: Live | undefined }) {
  const { folders, searchable, filter, setFilter } = useFolderSearch(overview);
  return (
    <>
      {searchable && <FolderSearch filter={filter} onFilter={setFilter} />}
      <Card className="divide-y divide-muted">
        {folders.length === 0 && (
          <p className="px-5 py-10 text-center text-muted-foreground">
            {overview.folders.length === 0 ? m.folders_none() : m.folders_none_found()}
          </p>
        )}
        {folders.map((folder) => (
          <FolderRow key={folder.id} overview={overview} live={live} folder={folder} />
        ))}
      </Card>
    </>
  );
}

function FolderRow({
  overview,
  live,
  folder,
}: {
  overview: Overview;
  live: Live | undefined;
  folder: Folder;
}) {
  const count = holders(overview, folder.id).length;
  const badge = folderBadge(overview, live, folder.id);
  const size = folderSize(live, folder.id);
  return (
    <Link
      to="/folders/$folderId"
      params={{ folderId: folder.id }}
      className="flex items-center gap-3 px-5 py-4 hover:bg-subtle"
    >
      <div className="grid size-9 shrink-0 place-items-center rounded-lg bg-muted">
        <FolderIcon className="size-[18px]" aria-hidden="true" />
      </div>
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="flex flex-wrap items-center gap-x-2">
          <span className="min-w-0 font-medium wrap-anywhere">{folder.label}</span>
          <Badge tone={badge.tone}>{badge.text}</Badge>
        </span>
        <span className="text-xs text-muted-foreground">
          {size && `${size} · `}
          {byCount(count, m.folders_on_devices_one, () => m.folders_on_devices_other({ count }))}
        </span>
      </div>
      <ChevronRight className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
    </Link>
  );
}
