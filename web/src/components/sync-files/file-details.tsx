import type { Author, WhyItem } from "../../api/types";
import { formatBytes } from "../../lib/live";
import type { ConflictCopy, SyncFile } from "../../lib/sync-files";
import { cn } from "../../lib/utils";
import { authorName, dateTime, missingText, reasonText, sizes } from "../../lib/why";
import { m } from "../../paraglide/messages.js";
import type { TreeContext } from "./context";
import { FileActions } from "./file-actions";

type Version = {
  at?: number | null;
  size?: string;
  author?: Author | null;
  /** Statt Datum und Größe: „gelöscht“, „noch nicht da“. */
  text?: string;
  newer?: boolean;
};

/** Der Stand einer Seite: wann, wie groß, von wem. */
function VersionBox({
  name,
  version,
  context,
}: {
  name: string;
  version: Version;
  context: TreeContext;
}) {
  const facts = version.text ?? `${dateTime(version.at ?? null)} · ${version.size}`;
  return (
    <div
      className={cn(
        "flex min-w-0 flex-col gap-0.5 rounded-lg border bg-card px-3 py-2 text-[13px]",
        version.newer ? "border-warn-border" : "border-border",
      )}
    >
      <dt className="flex items-center justify-between gap-2 font-mono text-xs text-muted-foreground">
        <span className="truncate">{name}</span>
        {version.newer && (
          <span className="rounded-full bg-warn px-1.5 font-sans font-medium text-warn-foreground">
            {m.files_version_newer()}
          </span>
        )}
      </dt>
      <dd className="tabular-nums">{facts}</dd>
      {version.author && (
        <dd className="text-xs text-muted-foreground">
          {m.files_version_by({ author: authorName(version.author, context.devices) })}
        </dd>
      )}
    </div>
  );
}

/** Der Stand einer Seite aus der Antwort, oder warum es dort keinen gibt. */
function versionOf(item: WhyItem, side: "server" | "device"): Version {
  const version = item[side];
  if (!version) return { text: missingText(item, side) };
  if (version.deleted) return { text: m.files_version_deleted(), author: version.changedBy };
  return {
    at: version.modified,
    size: sizes(item.device, item.server)[side],
    author: version.changedBy,
    newer: item.newer === side,
  };
}

const copyVersion = (copy: ConflictCopy): Version => ({
  at: copy.modified,
  size: formatBytes(copy.size),
  author: copy.changedBy,
});

/** Unter einer Datei: beide Stände nebeneinander, der Grund und was sich tun lässt. */
export function FileDetails({ file, context }: { file: SyncFile; context: TreeContext }) {
  const { device, devices } = context;
  const { item, copy } = file;
  const server = item
    ? versionOf(item, "server")
    : file.server
      ? copyVersion(copy)
      : { text: m.files_version_none() };
  return (
    <div className="flex flex-col gap-3">
      <dl className="grid max-w-2xl gap-2 sm:grid-cols-2">
        <VersionBox name={m.server()} version={server} context={context} />
        <VersionBox
          name={device.name}
          version={item ? versionOf(item, "device") : copyVersion(copy)}
          context={context}
        />
      </dl>
      <p className="text-[13px] [overflow-wrap:anywhere]">
        {item ? reasonText(item, device, devices) : m.files_reason_conflict()}
      </p>
      {item && <FileActions item={item} context={context} />}
    </div>
  );
}
