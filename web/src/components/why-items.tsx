import { ChevronRight, CircleAlert, CircleCheck, CircleDot, Copy, Info } from "lucide-react";
import { useState } from "react";
import type { Why, WhyItem, WhyVersion } from "../api/types";
import { byCount } from "../lib/i18n";
import { formatBytes, formatCount } from "../lib/live";
import { cn } from "../lib/utils";
import { authorName, type Context, dateTime, fileName, itemText, sizes } from "../lib/why";
import {
  filterItems,
  type Group,
  groupByDir,
  type Kind,
  type Missing,
  totals,
} from "../lib/why-list";
import { m } from "../paraglide/messages.js";
import { Input } from "./ui/input";

/** How many files a group shows before "show more". */
const PAGE = 50;
/** From this many files on, a search field helps. */
const SEARCH_FROM = 10;

const CATEGORY_ICON = {
  problem: { Icon: CircleAlert, className: "text-danger" },
  stuck: { Icon: CircleDot, className: "text-warn-foreground" },
  normal: { Icon: CircleCheck, className: "text-info-foreground dark:text-info-accent" },
  info: { Icon: Info, className: "text-muted-foreground" },
} as const;

const KIND_CATEGORY: Record<Kind, keyof typeof CATEGORY_ICON> = {
  failed: "problem",
  ignored: "problem",
  keptLocal: "stuck",
  localDeleted: "stuck",
  conflicts: "stuck",
  moving: "normal",
  deletePending: "normal",
  updating: "normal",
  localOnly: "info",
};

const filesCount = (count: number) =>
  byCount(count, m.why_files_one, () => m.why_files_other({ count: formatCount(count) }));

function kindLabel(kind: Kind, why: Why, context: Context): string {
  const device = context.device.name;
  switch (kind) {
    case "moving":
      return context.device.online ? m.why_total_moving() : m.why_total_moving_offline({ device });
    case "keptLocal":
      return m.why_total_kept_local({ device });
    case "localDeleted":
      return m.why_total_local_deleted({ device });
    case "localOnly":
      return m.why_total_local_only({ device });
    case "deletePending":
      return m.why_total_delete_pending();
    case "updating":
      return m.why_total_updating();
    case "ignored":
      return m.why_total_ignored();
    case "conflicts":
      return m.why_total_conflicts({ device });
    case "failed": {
      const failure = why.items.find((i) => i.reason === "failed" && i.failure !== "other");
      if (failure?.failure === "noPermission") return m.why_total_failed_no_permission();
      if (failure?.failure === "noSpace") return m.why_total_failed_no_space();
      return m.why_total_failed();
    }
  }
}

/** One side of a file: where, when, how big, by whom; marked when it is the newer one. */
function VersionLine({
  label,
  version,
  size,
  newer,
  context,
}: {
  label: string;
  version: WhyVersion | null;
  size: string | undefined;
  newer: boolean;
  context: Context;
}) {
  const facts = !version
    ? m.why_not_there()
    : version.deleted
      ? m.why_deleted()
      : [
          dateTime(version.modified),
          size,
          version.changedBy
            ? m.why_changed_by({ author: authorName(version.changedBy, context.devices) })
            : undefined,
        ]
          .filter(Boolean)
          .join(" · ");
  return (
    <div className="grid grid-cols-[6.5rem_1fr] gap-2 text-xs sm:grid-cols-[8rem_1fr]">
      <dt className="truncate font-mono font-medium">{label}</dt>
      <dd className="flex flex-wrap items-center gap-1.5 text-muted-foreground tabular-nums">
        {facts}
        {newer && (
          <span className="rounded-full border border-ok-border bg-ok-surface px-1.5 text-[10px] font-medium text-ok-foreground">
            {m.why_newer()}
          </span>
        )}
      </dd>
    </div>
  );
}

function ItemRow({ item, context }: { item: WhyItem; context: Context }) {
  const { Icon, className } = CATEGORY_ICON[item.category];
  const shown = sizes(item.device, item.server);
  return (
    <li className="flex gap-3 border-t border-border py-3 first:border-0">
      <Icon className={cn("mt-0.5 size-4 shrink-0", className)} aria-hidden="true" />
      <div className="flex min-w-0 flex-1 flex-col gap-1.5">
        <p className="font-medium break-words" title={item.path}>
          {fileName(item.path)}
        </p>
        <p className="text-[13px]">{itemText(item, context)}</p>
        {(item.device || item.server) && (
          <dl className="flex flex-col gap-1">
            <VersionLine
              label={context.device.name}
              version={item.device}
              size={shown.device}
              newer={item.newer === "device"}
              context={context}
            />
            {item.reason !== "localOnly" && (
              <VersionLine
                label={m.server()}
                version={item.server}
                size={shown.server}
                newer={item.newer === "server"}
                context={context}
              />
            )}
          </dl>
        )}
      </div>
    </li>
  );
}

/** A directory with its files, folded unless something in it needs a look. */
function GroupRow({ group, open, context }: { group: Group; open: boolean; context: Context }) {
  const [shown, setShown] = useState(PAGE);
  const rest = group.items.length - shown;
  return (
    <li>
      <details open={open} className="group border-t border-border first:border-0">
        <summary className="flex cursor-pointer list-none items-center gap-2 py-2 text-[13px]">
          <ChevronRight
            className="size-4 shrink-0 transition-transform group-open:rotate-90"
            aria-hidden="true"
          />
          <span className="min-w-0 flex-1 font-mono break-all">
            {group.dir || m.why_top_level()}
          </span>
          <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
            {filesCount(group.items.length)}
          </span>
        </summary>
        <ul className="pl-6">
          {group.items.slice(0, shown).map((item) => (
            <ItemRow key={item.path} item={item} context={context} />
          ))}
        </ul>
        {rest > 0 && (
          <button
            type="button"
            onClick={() => setShown(shown + PAGE)}
            className="mb-2 ml-6 min-h-6 cursor-pointer text-xs font-medium underline underline-offset-2 pointer-coarse:min-h-11"
          >
            {m.why_more_in_group({ count: formatCount(Math.min(rest, PAGE)) })}
          </button>
        )}
      </details>
    </li>
  );
}

/** Files and bytes per reason, the pressing ones first; each one filters the list below. */
function Totals({
  why,
  context,
  missing,
  kind,
  onKind,
}: {
  why: Why;
  context: Context;
  missing: Missing;
  kind: Kind | undefined;
  onKind: (kind: Kind | undefined) => void;
}) {
  const rows = totals(why, missing);
  if (rows.length === 0) return null;
  return (
    <section aria-labelledby="why-totals" className="flex flex-col gap-1.5">
      <h3 id="why-totals" className="text-sm font-semibold">
        {m.why_totals_title()}
      </h3>
      <p className="text-xs text-muted-foreground">{m.why_filter_hint()}</p>
      <ul className="flex flex-col overflow-hidden rounded-lg border border-border">
        {rows.map((row) => {
          const { Icon, className } = CATEGORY_ICON[KIND_CATEGORY[row.kind]];
          return (
            <li key={row.kind} className="border-t border-border first:border-0">
              <button
                type="button"
                aria-pressed={kind === row.kind}
                onClick={() => onKind(kind === row.kind ? undefined : row.kind)}
                className={cn(
                  "flex w-full cursor-pointer flex-wrap items-center gap-x-3 gap-y-0.5 px-3 py-2 text-left text-[13px] hover:bg-muted",
                  kind === row.kind && "bg-muted",
                )}
              >
                <Icon className={cn("size-4 shrink-0", className)} aria-hidden="true" />
                <span className="min-w-0 flex-1 font-medium">
                  {kindLabel(row.kind, why, context)}
                </span>
                <span className="text-xs text-muted-foreground tabular-nums">
                  {filesCount(row.count)}
                  {row.bytes > 0 ? ` · ${formatBytes(row.bytes)}` : ""}
                </span>
              </button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function ConflictCopies({ why, context }: { why: Why; context: Context }) {
  return (
    <section aria-labelledby="why-copies" className="flex flex-col gap-1">
      <h3 id="why-copies" className="text-sm font-semibold">
        {m.why_total_conflicts({ device: context.device.name })}
      </h3>
      <ul>
        {why.conflicts.map((copy) => (
          <li
            key={copy.path}
            className="flex gap-3 border-t border-border py-2 text-xs first:border-0"
          >
            <Copy className="mt-0.5 size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
            <div className="min-w-0">
              <p className="font-mono break-all">{copy.path}</p>
              <p className="text-muted-foreground">
                {[
                  dateTime(copy.modified),
                  formatBytes(copy.size),
                  copy.changedBy
                    ? m.why_changed_by({ author: authorName(copy.changedBy, context.devices) })
                    : undefined,
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </p>
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The files behind the answer: totals by reason, a filter and search, groups by directory. */
export function WhyItems({
  why,
  context,
  missing,
  onMore,
}: {
  why: Why;
  context: Context;
  missing: Missing;
  onMore: (() => void) | undefined;
}) {
  const [kind, setKind] = useState<Kind>();
  const [search, setSearch] = useState("");
  const files = kind === "conflicts" ? [] : filterItems(why.items, kind, search);
  const groups = groupByDir(files);
  const showCopies = (kind === undefined || kind === "conflicts") && why.conflicts.length > 0;
  return (
    <>
      <Totals why={why} context={context} missing={missing} kind={kind} onKind={setKind} />
      {why.items.length >= SEARCH_FROM && (
        <Input
          type="search"
          aria-label={m.why_search()}
          placeholder={m.why_search()}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      )}
      {groups.length > 0 && (
        <ul aria-label={kind ? kindLabel(kind, why, context) : m.why_filter_all()}>
          {groups.map((group) => (
            <GroupRow
              key={`${kind ?? ""}/${search}/${group.dir}`}
              group={group}
              open={group.pressing || groups.length <= 2}
              context={context}
            />
          ))}
        </ul>
      )}
      {groups.length === 0 && !showCopies && why.items.length > 0 && (
        <p className="text-sm text-muted-foreground">{m.why_no_match()}</p>
      )}
      {showCopies && <ConflictCopies why={why} context={context} />}
      {onMore && (
        <button
          type="button"
          onClick={onMore}
          className="min-h-6 cursor-pointer self-start text-sm font-medium underline underline-offset-2 pointer-coarse:min-h-11"
        >
          {m.why_load_more()}
        </button>
      )}
    </>
  );
}
