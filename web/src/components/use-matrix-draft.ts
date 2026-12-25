import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";
import type { Overview, ShareChange } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { EMPTY_MATRIX, type MatrixDraft } from "../lib/draft-store";
import { withoutSent } from "../lib/drafts";
import { type CellMode, editedCells, setCell } from "../lib/matrix";
import { useDrafts } from "./drafts";

type Sent = { changes: ShareChange[]; draft: MatrixDraft; done: string };

/** The matrix' draft and sending it; `sending` also after leaving the page and coming back. */
export function useMatrixDraft(overview: Overview, onApplied: (done: string) => void) {
  const [drafts, setDrafts] = useDrafts();
  const queryClient = useQueryClient();
  const { matrix, sending } = drafts;
  const change = useCallback(
    (next: (now: MatrixDraft) => MatrixDraft) =>
      setDrafts((current) => ({ ...current, matrix: next(current.matrix) })),
    [setDrafts],
  );
  const finish = (next: (now: MatrixDraft) => MatrixDraft) =>
    setDrafts((current) => ({
      ...current,
      matrix: next(current.matrix),
      sending: { ...current.sending, matrix: undefined },
    }));

  const apply = useMutation({
    mutationFn: ({ changes }: Sent) => api.applyShares(changes),
    onMutate: ({ draft }) =>
      setDrafts((current) => ({ ...current, sending: { ...current.sending, matrix: draft } })),
    onSuccess: async (_revision, { draft: sent, done }) => {
      onApplied(done);
      await refresh(queryClient);
      finish((now) => ({
        cells: new Map(
          Object.entries(
            withoutSent(Object.fromEntries(now.cells), Object.fromEntries(sent.cells)),
          ),
        ),
        paths: withoutSent(now.paths, sent.paths),
      }));
    },
    onError: () => {
      const latest = queryClient.getQueryData(overviewQuery.queryKey) ?? overview;
      finish((now) => ({ ...now, cells: editedCells(latest, now.cells) }));
    },
  });

  // For `setMode`, which stays the same function: with a new one, every cell would draw again.
  const latest = useRef({ overview, apply });
  useEffect(() => {
    latest.current = { overview, apply };
  });
  /** The error was about the draft as it was. Not while sending: that would hide how it ends. */
  const forgetError = useCallback(() => {
    if (latest.current.apply.isError) latest.current.apply.reset();
  }, []);
  const setMode = useCallback(
    (folderId: string, deviceId: string, mode: CellMode) => {
      forgetError();
      setDrafts((current) => ({
        ...current,
        matrix: {
          ...current.matrix,
          cells: setCell(
            latest.current.overview,
            current.matrix.cells,
            folderId,
            deviceId,
            mode,
            current.sending.matrix?.cells,
          ),
        },
      }));
    },
    [setDrafts, forgetError],
  );

  return {
    ...matrix,
    sending: sending.matrix?.cells,
    error: apply.error,
    /** `done` is what to say once the changes are saved. */
    apply: (changes: ShareChange[], done: string) => apply.mutate({ changes, draft: matrix, done }),
    discard: () => {
      forgetError();
      change(() => EMPTY_MATRIX);
    },
    setMode,
    setPath: (key: string, path: string) => {
      forgetError();
      change((now) => ({ ...now, paths: { ...now.paths, [key]: path } }));
    },
  };
}
