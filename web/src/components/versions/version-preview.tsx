import { useQuery } from "@tanstack/react-query";
import { Download } from "lucide-react";
import { useMemo, useState } from "react";
import type { FileContent, VersionRef } from "../../api/types";
import { api } from "../../backend";
import { conflictLines, type DiffLine } from "../../lib/diff";
import { errorMessage } from "../../lib/errors";
import { dateTime } from "../../lib/format";
import { formatBytes } from "../../lib/live";
import { m } from "../../paraglide/messages.js";
import { DiffText } from "../diff-text";
import { Button } from "../ui/button";
import { Dialog, DialogContent, DialogTrigger } from "../ui/dialog";
import { RunError, useRun } from "./restore-dialog";

function Side({
  title,
  file,
  lines,
}: {
  title: string;
  file: FileContent | null;
  lines: DiffLine[] | undefined;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <span className="text-[13px] font-medium">{title}</span>
        <span className="text-xs text-muted-foreground">
          {file ? formatBytes(file.size) : m.versions_deleted()}
        </span>
      </div>
      {!file ? null : lines ? (
        <DiffText lines={lines} />
      ) : (
        <p className="rounded-md bg-subtle p-3 text-[13px] text-muted-foreground">
          {m.conflict_no_preview()}
        </p>
      )}
    </div>
  );
}

/** Die Version neben der Datei, die jetzt im Ordner liegt, mit den Unterschieden. */
function Comparison({ folderId, version }: { folderId: string; version: VersionRef }) {
  const content = useQuery({
    queryKey: ["version-content", folderId, version.path, version.versionTime],
    queryFn: () => api.versionContent(folderId, version),
  });
  const current = content.data?.current;
  const old = content.data?.version;
  const lines = useMemo(() => conflictLines(current, old), [current, old]);
  if (content.error)
    return (
      <p role="alert" className="text-sm text-danger">
        {errorMessage(content.error)}
      </p>
    );
  if (!content.data) return null;
  return (
    <div className="grid grid-cols-[repeat(auto-fit,minmax(min(240px,100%),1fr))] gap-3">
      <Side
        title={m.versions_preview_version()}
        file={content.data.version}
        lines={lines?.filter((l) => l.kind !== "removed")}
      />
      <Side
        title={m.versions_preview_current()}
        file={content.data.current}
        lines={lines?.filter((l) => l.kind !== "added")}
      />
    </div>
  );
}

/** „Ansehen“: Vorschau, Herunterladen und Wiederherstellen ohne weitere Rückfrage. */
export function VersionPreview({
  folderId,
  version,
  onRestore,
}: {
  folderId: string;
  version: VersionRef;
  onRestore: (versions: VersionRef[]) => Promise<unknown>;
}) {
  const [open, setOpen] = useState(false);
  const { run, pending, error } = useRun(
    () => onRestore([version]),
    () => setOpen(false),
  );
  const date = dateTime(version.versionTime);
  const name = version.path.split("/").pop() ?? version.path;
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          variant="ghost"
          size="sm"
          aria-label={m.versions_show_label({ path: version.path, date })}
        >
          {m.versions_show()}
        </Button>
      </DialogTrigger>
      <DialogContent
        className="max-w-3xl"
        title={m.versions_preview_title({ path: name, date })}
        description={<span className="font-mono break-all">{version.path}</span>}
      >
        <Comparison folderId={folderId} version={version} />
        <RunError error={error} />
        <div className="flex flex-wrap justify-end gap-2">
          <Button variant="outline" asChild>
            <a href={api.versionFileUrl(folderId, version)} download={name}>
              <Download aria-hidden="true" />
              {m.versions_download()}
            </a>
          </Button>
          <Button disabled={pending} onClick={run}>
            {m.versions_preview_restore()}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
