import type { FormEvent } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { MAX_LABEL } from "../lib/folder-list";
import { m } from "../paraglide/messages.js";
import { FolderIgnores } from "./folder-ignores";
import { FolderRemove } from "./folder-remove";
import { FolderVersioning } from "./folder-versioning";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { DoneNote, ErrorNote } from "./ui/feedback";
import { Input } from "./ui/input";
import { useSavedField } from "./use-saved-field";

/** Name, versions on the server, ignore patterns and removal of a folder. */
export function FolderSettings({ folder }: { folder: Folder }) {
  return (
    <div className="flex flex-col gap-4">
      <FolderName folder={folder} />
      <FolderVersioning folder={folder} />
      <FolderIgnores folder={folder} />
      <FolderRemove folder={folder} />
    </div>
  );
}

function FolderName({ folder }: { folder: Folder }) {
  const label = useSavedField(folder.label, (sent) => api.updateFolder(folder.id, { label: sent }));
  const { save } = label;
  const rename = (event: FormEvent) => {
    event.preventDefault();
    save.mutate(label.value);
  };
  return (
    <Card className="flex flex-col gap-4 p-5">
      <h2 className="text-base font-semibold">{m.name()}</h2>
      <form onSubmit={rename} className="flex flex-wrap gap-2">
        <Input
          aria-label={m.settings_name_label()}
          className="max-w-sm"
          maxLength={MAX_LABEL}
          value={label.value}
          onChange={(e) => label.set(e.target.value)}
        />
        <Button
          type="submit"
          variant="outline"
          disabled={!label.value.trim() || label.value === folder.label || save.isPending}
        >
          {m.settings_rename()}
        </Button>
      </form>
      <ErrorNote error={save.error} />
      <DoneNote text={save.isSuccess && !label.edited ? m.saved() : undefined} />
    </Card>
  );
}
