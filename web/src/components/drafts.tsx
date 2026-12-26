import { useQuery } from "@tanstack/react-query";
import {
  createContext,
  type Dispatch,
  type ReactNode,
  type SetStateAction,
  use,
  useEffect,
  useMemo,
  useState,
} from "react";
import { overviewQuery } from "../backend/queries";
import { type Drafts, loadDrafts, saveDrafts, settled } from "../lib/draft-store";

type DraftsState = [Drafts, Dispatch<SetStateAction<Drafts>>];

const DraftsContext = createContext<DraftsState | undefined>(undefined);

/**
 * Keeps unsaved changes while moving between pages, and in this tab through a reload (as for
 * another language) and an ended session, until they are saved, discarded or someone else made them.
 */
export function DraftsProvider({ children }: { children: ReactNode }) {
  const [current, setCurrent] = useState<Drafts>(() => loadDrafts(sessionStorage));
  useEffect(() => saveDrafts(sessionStorage, current), [current]);
  // Only listens: the pages load the overview.
  const { data: overview } = useQuery({ ...overviewQuery, enabled: false });
  useEffect(() => {
    if (overview) setCurrent((now) => settled(overview, now));
  }, [overview]);
  const drafts = useMemo(() => [current, setCurrent] as DraftsState, [current]);
  return <DraftsContext value={drafts}>{children}</DraftsContext>;
}

export function useDrafts() {
  const drafts = use(DraftsContext);
  if (!drafts) throw new Error("useDrafts outside DraftsProvider");
  return drafts;
}
