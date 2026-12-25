import { Search } from "lucide-react";
import { useState } from "react";
import type { Overview } from "../api/types";
import { type FolderFilter, filterFolders, NO_FILTER, SEARCH_FROM } from "../lib/folder-list";
import { m } from "../paraglide/messages.js";
import { Input } from "./ui/input";
import { useLive } from "./use-live";

/** The folders to show, and what the search above a long list needs. */
export function useFolderSearch(overview: Overview) {
  const [filter, setFilter] = useState<FolderFilter>(NO_FILTER);
  const searchable = overview.folders.length >= SEARCH_FROM;
  const found = useLive((live) => filterFolders(overview, live, filter));
  return {
    searchable,
    filter,
    setFilter,
    folders: searchable ? found : overview.folders,
  };
}

/** Search by name and „only what is not in sync“. */
export function FolderSearch({
  filter,
  onFilter,
}: {
  filter: FolderFilter;
  onFilter: (filter: FolderFilter) => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
      <div className="relative min-w-48 flex-1">
        <Search
          className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          type="search"
          aria-label={m.folders_search()}
          placeholder={m.folders_search()}
          value={filter.search}
          onChange={(event) => onFilter({ ...filter, search: event.target.value })}
          className="pl-9"
        />
      </div>
      <label className="flex min-h-9 cursor-pointer items-center gap-2 text-sm pointer-coarse:min-h-11">
        <input
          type="checkbox"
          checked={filter.unsettled}
          onChange={(event) => onFilter({ ...filter, unsettled: event.target.checked })}
          className="size-4 accent-primary"
        />
        {m.folders_unsettled()}
      </label>
    </div>
  );
}
