import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { lineChanges, linesOf, sameLines } from "../lib/ignore-lines";
import { m } from "../paraglide/messages.js";
import { IgnoreTemplates } from "./ignore-templates";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { DoneNote, ErrorNote } from "./ui/feedback";
import { Field } from "./ui/input";

/** The text as edited here, and the patterns stored when that began. */
type Edit = { text: string; base: readonly string[] };

/**
 * The ignore patterns, saved as a whole. What someone else saved while this text was being edited
 * is shown and never overwritten unasked; right before saving, the server is asked once more.
 */
export function FolderIgnores({ folder }: { folder: Folder }) {
  const [edit, setEdit] = useState<Edit>();
  const queryClient = useQueryClient();
  const stored = folder.ignorePatterns;
  const save = useMutation({
    mutationFn: async (sent: Edit) => {
      const latest = await queryClient.fetchQuery({ ...overviewQuery, staleTime: 0 });
      const now = latest.folders.find((f) => f.id === folder.id)?.ignorePatterns;
      // The new state is in the cache now, and the conflict shows.
      if (now && !sameLines(now, sent.base)) return false;
      await api.updateFolder(folder.id, { ignorePatterns: linesOf(sent.text) });
      return true;
    },
    onSuccess: async (saved, sent) => {
      if (!saved) return;
      await refresh(queryClient);
      // What was typed meanwhile builds on what is stored now.
      setEdit((now) =>
        now && now.text !== sent.text ? { ...now, base: linesOf(sent.text) } : undefined,
      );
    },
  });
  // What this page sent itself is no one else's change, even before the answer is here. Right after
  // it, `stored` is for a moment what it was before.
  const sent = save.variables;
  const ownSaved = sent && sameLines(linesOf(sent.text), stored);
  const outdated = sent && sameLines(sent.base, stored);
  const base = edit && !ownSaved ? edit.base : stored;
  // Typed and taken back is no edit, but while saving it is: what is stored is about to change.
  const own = edit && (save.isPending || !sameLines(linesOf(edit.text), base));
  // Without one, the text stays as typed (an empty line more) until the patterns change.
  const active = edit && (own || sameLines(base, stored)) ? edit : undefined;
  const text = active?.text ?? stored.join("\n");
  const lines = linesOf(text);
  const changed = !sameLines(lines, stored);
  const conflict = active !== undefined && changed && !outdated && !sameLines(base, stored);
  const change = (next: string) => {
    if (!save.isPending) save.reset();
    setEdit({ text: next, base: active ? base : stored });
  };

  return (
    <Card className="flex flex-col gap-3 p-5">
      <h2 className="text-base font-semibold">{m.settings_ignore()}</h2>
      <IgnoreTemplates
        folderId={folder.id}
        lines={lines}
        onApply={(next) => change(next.join("\n"))}
      />
      <Field label={m.settings_ignore_label()}>
        {(id) => (
          <textarea
            id={id}
            rows={6}
            value={text}
            onChange={(e) => change(e.target.value)}
            placeholder={"node_modules/\n*.log"}
            className="w-full rounded-md border border-border bg-background px-3 py-2 font-mono text-[13px]"
          />
        )}
      </Field>
      {conflict && (
        <Conflict
          base={base}
          stored={stored}
          onTake={() => setEdit(undefined)}
          onKeep={() => setEdit({ ...active, base: stored })}
        />
      )}
      <div className="flex items-center justify-between gap-3">
        <a
          href="https://docs.syncthing.net/users/ignoring.html"
          target="_blank"
          rel="noreferrer"
          className="text-[13px] text-muted-foreground underline"
        >
          {m.settings_ignore_syntax()}
        </a>
        <Button
          variant="outline"
          disabled={!changed || conflict || save.isPending}
          onClick={() => save.mutate({ text, base: active ? base : stored })}
        >
          {m.settings_ignore_save()}
        </Button>
      </div>
      <ErrorNote error={save.error} />
      <DoneNote text={save.data && !changed ? m.saved() : undefined} />
    </Card>
  );
}

/** What someone else changed, and the choice between their patterns and the text here. */
function Conflict({
  base,
  stored,
  onTake,
  onKeep,
}: {
  base: readonly string[];
  stored: readonly string[];
  onTake: () => void;
  onKeep: () => void;
}) {
  const { added, removed } = lineChanges(base, stored);
  const list = (lines: readonly string[]) => lines.join(", ");
  return (
    <div
      role="alert"
      className="flex flex-col gap-2 rounded-lg border border-warn-border bg-warn p-3 text-[13px] text-warn-foreground"
    >
      <p className="font-medium">{m.settings_ignore_conflict()}</p>
      <div className="flex flex-col wrap-anywhere">
        {added.length > 0 && <p>{m.settings_ignore_conflict_added({ lines: list(added) })}</p>}
        {removed.length > 0 && (
          <p>{m.settings_ignore_conflict_removed({ lines: list(removed) })}</p>
        )}
        {added.length + removed.length === 0 && <p>{m.settings_ignore_conflict_order()}</p>}
      </div>
      <div className="flex flex-wrap gap-2 text-foreground">
        <Button size="sm" variant="outline" onClick={onTake}>
          {m.settings_ignore_take()}
        </Button>
        <Button size="sm" variant="outline" onClick={onKeep}>
          {m.settings_ignore_keep()}
        </Button>
      </div>
    </div>
  );
}
