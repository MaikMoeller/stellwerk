import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useNavigate, useRouter } from "@tanstack/react-router";
import { useEffect, useRef, useState } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { m } from "../paraglide/messages.js";
import { useNotice } from "./notice";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Dialog, DialogClose, DialogContent, DialogTrigger } from "./ui/dialog";
import { ErrorNote } from "./ui/feedback";

/**
 * Removing a folder everywhere. The copy on the server stays unless the admin ticks the box:
 * it holds the versions, and a folder removed by mistake can come back from it.
 */
export function FolderRemove({ folder }: { folder: Folder }) {
  const [deleteHubCopy, setDeleteHubCopy] = useState(false);
  const queryClient = useQueryClient();
  const navigate = useNavigate();
  const router = useRouter();
  const notify = useNotice();
  /** Whether the dialog, which shows the error, is open: not once it is closed or the page left. */
  const open = useRef(false);
  useEffect(
    () => () => {
      open.current = false;
    },
    [],
  );
  /** Deleting the copy takes a while: whoever has left this page meanwhile stays where they are. */
  const leave = async () => {
    const here = router.state.location.pathname === `/folders/${encodeURIComponent(folder.id)}`;
    if (here) await navigate({ to: "/folders" });
  };
  /**
   * The server removes the folder first, so the answer may fail although the folder is gone, and
   * this page and its message with it.
   */
  const explain = async (error: Error, withCopy: boolean) => {
    const seen = open.current;
    const known = await queryClient
      .fetchQuery({ ...overviewQuery, staleTime: 0 })
      .catch(() => queryClient.getQueryData(overviewQuery.queryKey));
    if (known && !known.folders.some((f) => f.id === folder.id)) {
      if (withCopy) notify(m.settings_remove_copy_unclear({ folder: folder.label }));
      await leave();
    } else if (!seen) {
      notify(m.settings_remove_failed({ folder: folder.label, error: errorMessage(error) }));
    }
  };
  const remove = useMutation({
    mutationFn: (withCopy: boolean) => api.deleteFolder(folder.id, withCopy),
    onSuccess: async ({ hubCopyDeleted }, withCopy) => {
      if (withCopy && !hubCopyDeleted) {
        notify(m.settings_remove_copy_left({ folder: folder.label }));
      }
      await refresh(queryClient);
      await leave();
    },
    // Not waited for, so that the error shows at once while the dialog is open.
    onError: (error, withCopy) => {
      void explain(error, withCopy);
    },
  });

  return (
    <Card className="flex flex-wrap items-center justify-between gap-4 border-danger/30 p-5">
      <div className="flex flex-col gap-0.5">
        <span className="font-medium">{m.settings_remove()}</span>
        <span className="text-[13px] text-muted-foreground">{m.settings_remove_hint()}</span>
      </div>
      <Dialog
        onOpenChange={(now) => {
          open.current = now;
          if (!now) setDeleteHubCopy(false);
        }}
      >
        <DialogTrigger asChild>
          <Button variant="destructive">{m.remove()}</Button>
        </DialogTrigger>
        <DialogContent
          title={m.settings_remove_title({ folder: folder.label })}
          description={m.settings_remove_description()}
        >
          <label className="flex cursor-pointer items-start gap-3">
            <input
              type="checkbox"
              className="mt-0.5 size-4 accent-danger"
              checked={deleteHubCopy}
              onChange={(e) => setDeleteHubCopy(e.target.checked)}
            />
            <span className="flex flex-col gap-0.5">
              <span className="text-sm font-medium">{m.settings_remove_hub_copy()}</span>
              <span className="text-[13px] text-muted-foreground">
                {m.settings_remove_hub_copy_hint()}
              </span>
            </span>
          </label>
          <ErrorNote error={remove.error} />
          <div className="flex justify-end gap-2">
            <DialogClose asChild>
              <Button variant="outline">{m.cancel()}</Button>
            </DialogClose>
            <Button
              variant="destructive"
              disabled={remove.isPending}
              onClick={() => remove.mutate(deleteHubCopy)}
            >
              {m.settings_remove_confirm_button()}
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </Card>
  );
}
