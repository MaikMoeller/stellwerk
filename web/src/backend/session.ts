import type { QueryClient } from "@tanstack/react-query";
import type { Session } from "../api/types";
import { sessionQuery } from "./queries";

/**
 * The session, asked for again once it is a minute old. While the server cannot be reached, for
 * instance during its restart, someone known to be logged in stays: an error page would throw
 * away unsaved changes. Once the session has ended, the next request says so (`createQueryClient`).
 */
export async function currentSession(queryClient: QueryClient): Promise<Session> {
  const known = queryClient.getQueryData(sessionQuery.queryKey);
  if (!known?.loggedIn) return queryClient.fetchQuery(sessionQuery);
  return queryClient.fetchQuery({ ...sessionQuery, retry: false }).catch(() => known);
}
