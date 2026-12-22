import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { Overview, ShareChange } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { withoutSent } from "../lib/drafts";
import { type CellMode, cycleCell, type Draft, editedCells, setCell } from "../lib/matrix";
import { EMPTY_MATRIX, type MatrixDraft, useDrafts } from "./drafts";

type Sent = { changes: ShareChange[]; draft: MatrixDraft; done: string };

/** The matrix' draft and sending it; `sending` also after leaving the page and coming back. */
export function useMatrixDraft(overview: Overview, onApplied: (done: string) => void) {
  const [drafts, setDrafts] = useDrafts();
  const queryClient = useQueryClient();
  const { matrix, sending } = drafts;
  const change = (next: (now: MatrixDraft) => MatrixDraft) =>
    setDrafts((current) => ({ ...current, matrix: next(current.matrix) }));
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

  const changeCells = (next: (cells: Draft) => Draft) =>
    change((now) => ({ ...now, cells: next(now.cells) }));
  const underWay = sending.matrix?.cells;

  return {
    ...matrix,
    sending: underWay,
    error: apply.error,
    /** `done` is what to say once the changes are saved. */
    apply: (changes: ShareChange[], done: string) => apply.mutate({ changes, draft: matrix, done }),
    discard: () => change(() => EMPTY_MATRIX),
    setMode: (folderId: string, deviceId: string, mode: CellMode) =>
      changeCells((cells) => setCell(overview, cells, folderId, deviceId, mode, underWay)),
    cycle: (folderId: string, deviceId: string) =>
      changeCells((cells) => cycleCell(overview, cells, folderId, deviceId, underWay)),
    setPath: (key: string, path: string) =>
      change((now) => ({ ...now, paths: { ...now.paths, [key]: path } })),
  };
}
