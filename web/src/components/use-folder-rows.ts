import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { Device, Folder, Overview, ShareChange } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import {
  editedFields,
  type FolderEdits,
  mapEdits,
  type Row,
  type RowEdit,
  storedRow,
} from "../lib/draft-store";
import { appliedText } from "../lib/draft-summary";
import { withoutSent } from "../lib/drafts";
import { waitingFor } from "../lib/matrix";
import { useDrafts } from "./drafts";

/** Mode and path of a folder per device as edited on its page, and what saving them sends. */
export function useFolderRows(overview: Overview, folder: Folder, devices: Device[]) {
  const stored = (deviceId: string): Row => storedRow(overview, folder.id, deviceId);
  // Only what was edited here; the rest follows the stored state, also when another tab or the
  // matrix changes it meanwhile.
  const [drafts, setDrafts] = useDrafts();
  const edits = drafts.folders[folder.id] ?? {};
  const shown = (deviceId: string): Row => ({ ...stored(deviceId), ...edits[deviceId] });
  const changeEdits = (change: (now: FolderEdits) => FolderEdits) =>
    setDrafts((current) => ({
      ...current,
      folders: { ...current.folders, [folder.id]: change(current.folders[folder.id] ?? {}) },
    }));
  const sending = drafts.sending.folders[folder.id];
  const setSending = (sent: FolderEdits | undefined) =>
    setDrafts((current) => {
      const { [folder.id]: _, ...others } = current.sending.folders;
      const folders = sent ? { ...others, [folder.id]: sent } : others;
      return { ...current, sending: { ...current.sending, folders } };
    });
  const queryClient = useQueryClient();

  const changes = devices.flatMap(({ id }) => changeOf(folder.id, id, shown(id), stored(id)));
  const save = useMutation({
    mutationFn: (sent: { changes: ShareChange[]; edits: FolderEdits; done: string }) =>
      api.applyShares(sent.changes),
    onMutate: (sent) => setSending(sent.edits),
    onSuccess: async (_revision, sent) => {
      await refresh(queryClient);
      changeEdits((now) =>
        mapEdits(now, (edit, id) => withoutSent<string | undefined>(edit, sent.edits[id] ?? {})),
      );
    },
    onError: () => {
      const latest = queryClient.getQueryData(overviewQuery.queryKey) ?? overview;
      changeEdits((now) =>
        mapEdits(now, (edit, id) => editedFields(edit, storedRow(latest, folder.id, id))),
      );
    },
    onSettled: () => setSending(undefined),
  });
  const offline = waitingFor(overview, changes);
  /** The error or the success was about the draft as it was. Not while saving, to see how it ends. */
  const forgetLast = () => save.isPending || save.reset();
  const set = (deviceId: string, patch: RowEdit) => {
    forgetLast();
    changeEdits((now) => ({
      ...now,
      [deviceId]: editedFields(
        { ...now[deviceId], ...patch },
        stored(deviceId),
        sending?.[deviceId],
      ),
    }));
  };

  return {
    shown,
    set,
    changed: changes.length > 0,
    sending: sending !== undefined,
    error: save.error,
    done: save.isSuccess && changes.length === 0 ? save.variables.done : undefined,
    save: () => save.mutate({ changes, edits, done: appliedText(changes.length, offline) }),
    discard: () => {
      forgetLast();
      changeEdits(() => ({}));
    },
  };
}

/** What the server gets for a device, nothing if its row is as stored. */
function changeOf(folderId: string, deviceId: string, row: Row, before: Row): ShareChange[] {
  const off = row.mode === "off";
  if (row.mode === before.mode && (off || row.path === before.path)) return [];
  return [
    {
      folderId,
      deviceId,
      mode: row.mode === "off" ? null : row.mode,
      path: off ? undefined : row.path.trim() || undefined,
    },
  ];
}
