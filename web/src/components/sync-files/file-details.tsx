import { Link } from "@tanstack/react-router";
import type { ReactNode } from "react";
import type { Author, WhyItem } from "../../api/types";
import { formatBytes } from "../../lib/live";
import type { ConflictCopy, SyncFile } from "../../lib/sync-files";
import { authorName, dateTime, missingText, sizes } from "../../lib/why";
import { explain, explainCopy, explainDecided } from "../../lib/why-explain";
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

/** Eine Zeile der Fakten, aufgebaut wie auf den Gerätekarten. */
function Fact({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[5.5rem_minmax(0,1fr)] items-baseline gap-3 border-t border-border py-2">
      <dt className="truncate text-xs text-muted-foreground" title={label}>
        {label}
      </dt>
      <dd className="flex min-w-0 flex-wrap items-baseline gap-x-2 tabular-nums [overflow-wrap:anywhere]">
        {children}
      </dd>
    </div>
  );
}

/** Der Stand einer Seite: wann, wie groß, von wem. */
function VersionFact({
  name,
  version,
  context,
}: {
  name: string;
  version: Version;
  context: TreeContext;
}) {
  return (
    <Fact label={name}>
      <span>{version.text ?? `${dateTime(version.at ?? null)} · ${version.size}`}</span>
      {version.author && (
        <span className="text-muted-foreground">
          {m.files_version_by({ author: authorName(version.author, context.devices) })}
        </span>
      )}
      {version.newer && (
        <span className="rounded-full bg-warn px-1.5 text-xs font-medium text-warn-foreground">
          {m.files_version_newer()}
        </span>
      )}
    </Fact>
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

/** Unter einer Datei: was los ist, was man tun kann, und erst dann die Stände und die Meldung. */
export function FileDetails({ file, context }: { file: SyncFile; context: TreeContext }) {
  const { device, devices, why, folder } = context;
  const { item, copy } = file;
  const server = item
    ? versionOf(item, "server")
    : file.server
      ? copyVersion(copy)
      : { text: m.files_version_none() };
  const said = !item
    ? explainCopy(copy, file.server !== undefined, device)
    : context.settled(item)
      ? explainDecided(device)
      : explain(item, why, device, devices, context.stopped);
  return (
    <div className="flex max-w-2xl flex-col gap-4 text-[13px] leading-5">
      <div className="flex flex-col gap-2">
        <p className="text-sm font-medium [overflow-wrap:anywhere]">{said.problem}</p>
        <p className="[overflow-wrap:anywhere]">
          <strong className="font-medium">{m.files_what_to_do()}:</strong> {said.advice}
        </p>
        {!item && file.server && (
          <Link
            to="/folders/$folderId"
            params={{ folderId: folder.id }}
            search={{ tab: "conflicts" }}
            className="inline-flex items-center self-start font-medium text-info-foreground underline-offset-4 hover:underline pointer-coarse:min-h-11 dark:text-info-accent"
          >
            {m.files_open_conflicts()}
          </Link>
        )}
      </div>
      {item && <FileActions item={item} context={context} />}
      <dl>
        <VersionFact name={m.server()} version={server} context={context} />
        <VersionFact
          name={device.name}
          version={item ? versionOf(item, "device") : copyVersion(copy)}
          context={context}
        />
        {said.message && (
          <Fact label={m.files_message()}>
            <span className="font-mono text-xs leading-5 text-muted-foreground">
              {said.message}
            </span>
          </Fact>
        )}
      </dl>
    </div>
  );
}
