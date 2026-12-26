import { keepPreviousData, type QueryClient, queryOptions } from "@tanstack/react-query";
import { sortFolders } from "../lib/folder-list";
import { api } from ".";

// Query keys and options in one place; mutations invalidate through `refresh`.

export const sessionQuery = queryOptions({
  queryKey: ["session"],
  queryFn: () => api.session(),
  staleTime: 60_000,
});

// The WebSocket (`useLiveUpdates`) keeps these fresh; the intervals are only a fallback.

export const overviewQuery = queryOptions({
  queryKey: ["overview"],
  queryFn: async () => {
    const overview = await api.overview();
    return { ...overview, folders: sortFolders(overview.folders) };
  },
  refetchInterval: 30_000,
});

export const statusQuery = queryOptions({
  queryKey: ["status"],
  queryFn: () => api.status(),
  refetchInterval: 30_000,
});

/** How much of the activity shows at first, and after each „show more“ up to what the API gives. */
export const EVENT_STEPS = [8, 50, 200, 500] as const;

export const eventsQuery = queryOptions({
  queryKey: ["events"],
  queryFn: () => api.events(EVENT_STEPS[0]),
  refetchInterval: 60_000,
});

/** More of the activity than {@link eventsQuery}; refreshed with it, as its key starts the same. */
export const moreEventsQuery = (limit: number) =>
  queryOptions({
    queryKey: ["events", limit],
    queryFn: () => api.events(limit),
    placeholderData: keepPreviousData,
    refetchInterval: 60_000,
  });

export const tokensQuery = queryOptions({
  queryKey: ["tokens"],
  queryFn: () => api.tokens(),
});

// A removed folder's copy becomes a leftover only once the hub has dropped the folder, a few
// seconds after the removal; the interval picks it up.
export const leftoversQuery = queryOptions({
  queryKey: ["leftovers"],
  queryFn: () => api.leftovers(),
  refetchInterval: 30_000,
});

/** The most files an answer lists (`protocol::out_of_sync::MAX_FILES`), so directories count in full. */
const MAX_FILES = 5_000;

/** Why a folder is not at 100 % on a device; asked of the device only while someone looks. */
export const whyQuery = (folderId: string, deviceId: string) =>
  queryOptions({
    queryKey: ["why", folderId, deviceId],
    queryFn: () => api.why(folderId, deviceId, MAX_FILES),
    refetchInterval: 10_000,
  });

export function refresh(queryClient: QueryClient) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: overviewQuery.queryKey }),
    queryClient.invalidateQueries({ queryKey: eventsQuery.queryKey }),
    queryClient.invalidateQueries({ queryKey: leftoversQuery.queryKey }),
  ]);
}
