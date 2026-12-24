import { useMutation, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useState } from "react";
import type { Folder, FolderPatch } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { MAX_LABEL } from "../lib/folder-list";
import { m } from "../paraglide/messages.js";
import { FolderRemove } from "./folder-remove";
import { FolderVersioning } from "./folder-versioning";
import { IgnoreTemplates } from "./ignore-templates";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Field, Input } from "./ui/input";

/** Name, versions on the server, ignore patterns and removal of a folder. */
export function FolderSettings({ folder }: { folder: Folder }) {
  const [label, setLabel] = useState(folder.label);
  const [ignores, setIgnores] = useState(folder.ignorePatterns.join("\n"));
  const queryClient = useQueryClient();
  // Two mutations, so each card shows its own pending state and error.
  const patchFolder = (patch: FolderPatch) => ({
    mutationFn: () => api.updateFolder(folder.id, patch),
    onSuccess: () => refresh(queryClient),
  });
  const renameFolder = useMutation(patchFolder({ label }));
  const rename = (event: FormEvent) => {
    event.preventDefault();
    renameFolder.mutate();
  };
  const ignoreLines = ignores
    .split("\n")
    .map((line) => line.trimEnd())
    .filter(Boolean);
  const saveIgnores = useMutation(patchFolder({ ignorePatterns: ignoreLines }));
  const ignoresChanged = ignoreLines.join("\n") !== folder.ignorePatterns.join("\n");

  return (
    <div className="flex flex-col gap-4">
      <Card className="flex flex-col gap-4 p-5">
        <h2 className="text-base font-semibold">{m.name()}</h2>
        <form onSubmit={rename} className="flex flex-wrap gap-2">
          <Input
            aria-label={m.settings_name_label()}
            className="max-w-sm"
            maxLength={MAX_LABEL}
            value={label}
            onChange={(e) => setLabel(e.target.value)}
          />
          <Button
            type="submit"
            variant="outline"
            disabled={!label.trim() || label === folder.label || renameFolder.isPending}
          >
            {m.settings_rename()}
          </Button>
        </form>
        {renameFolder.error && (
          <p className="text-sm text-danger">{errorMessage(renameFolder.error)}</p>
        )}
      </Card>
      <FolderVersioning folder={folder} />
      <Card className="flex flex-col gap-3 p-5">
        <h2 className="text-base font-semibold">{m.settings_ignore()}</h2>
        <IgnoreTemplates
          folderId={folder.id}
          lines={ignoreLines}
          onApply={(lines) => setIgnores(lines.join("\n"))}
        />
        <Field label={m.settings_ignore_label()}>
          {(id) => (
            <textarea
              id={id}
              rows={6}
              value={ignores}
              onChange={(e) => setIgnores(e.target.value)}
              placeholder={"node_modules/\n*.log"}
              className="w-full rounded-md border border-border bg-background px-3 py-2 font-mono text-[13px]"
            />
          )}
        </Field>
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
            disabled={!ignoresChanged || saveIgnores.isPending}
            onClick={() => saveIgnores.mutate()}
          >
            {m.settings_ignore_save()}
          </Button>
        </div>
        {saveIgnores.error && (
          <p className="text-sm text-danger">{errorMessage(saveIgnores.error)}</p>
        )}
      </Card>
      <FolderRemove folder={folder} />
    </div>
  );
}
