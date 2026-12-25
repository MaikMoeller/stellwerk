import { useQuery } from "@tanstack/react-query";
import type { Live } from "../api/types";
import { statusQuery } from "../backend/queries";

/**
 * What `read` makes of the live state. The component draws again only when that changed, not with
 * every update, and equal parts of it stay the same object. A component above many others uses
 * this instead of the whole state: Redact copies everything below a component that draws again.
 */
export function useLive<T>(read: (live: Live | undefined) => T): T {
  const { data } = useQuery({ ...statusQuery, select: read });
  return data ?? read(undefined);
}
