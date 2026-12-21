import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { FolderX, Trash2 } from "lucide-react";
import { useId } from "react";
import type { Leftover } from "../api/types";
import { api } from "../backend";
import { leftoversQuery, refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { formatBytes } from "../lib/live";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Card } from "./ui/card";

/** Directories on the hub that no folder uses any more; only shown when there are any. */
export function LeftoversCard() {
  const { data: leftovers } = useQuery(leftoversQuery);
  const titleId = useId();
  if (!leftovers?.length) return null;
  return (
    <Card role="region" aria-labelledby={titleId} className="mt-6 flex flex-col">
      <div className="flex flex-col gap-1 px-5 pt-5 pb-3">
        <h2 id={titleId} className="text-base font-semibold">
          {m.leftovers_title()}
        </h2>
        <p className="text-[13px] text-muted-foreground">{m.leftovers_hint()}</p>
      </div>
      <ul className="divide-y divide-muted border-t border-muted">
        {leftovers.map((leftover) => (
          <LeftoverRow key={leftover.name} leftover={leftover} />
        ))}
      </ul>
    </Card>
  );
}

function LeftoverRow({ leftover }: { leftover: Leftover }) {
  const queryClient = useQueryClient();
  const size = formatBytes(leftover.bytes);
  const remove = useMutation({
    mutationFn: () => api.deleteLeftover(leftover.name),
    onSuccess: () => refresh(queryClient),
  });
  return (
    <li className="flex flex-wrap items-center gap-3 px-5 py-3">
      <div className="grid size-9 place-items-center rounded-lg bg-muted">
        <FolderX className="size-[18px]" aria-hidden="true" />
      </div>
      <div className="flex flex-1 flex-col">
        <span className="font-mono text-sm">{leftover.name}</span>
        <span className="text-xs text-muted-foreground">{size}</span>
      </div>
      <Button
        variant="outline"
        size="icon"
        aria-label={m.leftovers_delete({ name: leftover.name })}
        disabled={remove.isPending}
        onClick={() => {
          if (window.confirm(m.leftovers_delete_confirm({ name: leftover.name, size }))) {
            remove.mutate();
          }
        }}
      >
        <Trash2 className="size-4" aria-hidden="true" />
      </Button>
      {remove.error && <p className="w-full text-sm text-danger">{errorMessage(remove.error)}</p>}
    </li>
  );
}
