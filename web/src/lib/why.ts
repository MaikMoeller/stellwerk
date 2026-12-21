import type { Author, Device, Why, WhyItem, WhyVersion } from "../api/types";
import { m } from "../paraglide/messages.js";
import { ago, nowSeconds } from "./format";
import { byCount, intlLocale } from "./i18n";
import { formatBytes, formatCount } from "./live";

// Why a device is not at 100 % in a folder, in plain words: one sentence first (what is going
// on, is it bad, do I have to do something), then the files. Pure functions over the answer of
// `GET /api/folders/{id}/devices/{device}/why` (crates/zentrale/src/why.rs).

/** What the person can do about local changes on a device that only receives. */
export type Action = "keepDevice" | "useServer";

export type Summary = {
  tone: "ok" | "info" | "warn";
  /** What is going on, in one sentence. */
  headline: string;
  /** Whether it is bad and whether something has to be done. */
  detail: string;
  /** Offered actions, the recommended one first. */
  actions: Action[];
  /** Extra lines: files only on the device, conflict copies, why the view is incomplete. */
  notes: string[];
};

/** Who the UI talks about. */
export type Context = {
  device: Device;
  devices: readonly Device[];
  /** All local changes the device reports in this folder; a revert takes every one of them. */
  localChanges: number;
  /** What the server counts as missing on the device; more than listed when the list was cut. */
  missing: number;
  /** For a device that is offline: its own changes the others lack, as it last reported them. */
  lastKnown?: { count: number; at: number };
  /** Whether "load more" can still fetch more files; true unless said otherwise. */
  canLoadMore?: boolean;
};

const count = (items: readonly WhyItem[], ...reasons: WhyItem["reason"][]) =>
  items.filter((i) => reasons.includes(i.reason)).length;

/** The file name without its directories. */
export const fileName = (path: string) => path.split("/").pop() ?? path;

/** The directory of a path with a trailing `/`, empty at the top. */
export const dirName = (path: string) => path.slice(0, path.length - fileName(path).length);

/** "Steamdeck", "Server", or "someone" for a device that is gone. */
export function authorName(author: Author | null, devices: readonly Device[]): string {
  if (!author) return m.event_someone();
  if (author.kind === "server") return m.server();
  return devices.find((d) => d.id === author.id)?.name ?? m.event_someone();
}

/** "13.11.2026, 21:40"; `at` in seconds. */
export function dateTime(at: number | null): string {
  if (at === null) return "—";
  return new Intl.DateTimeFormat(intlLocale(), { dateStyle: "medium", timeStyle: "short" }).format(
    at * 1000,
  );
}

/** "13.11." for a sentence; `at` in seconds. */
export function shortDate(at: number | null): string {
  if (at === null) return "—";
  return new Intl.DateTimeFormat(intlLocale(), { day: "numeric", month: "numeric" }).format(
    at * 1000,
  );
}

/**
 * The sizes of both versions; exact bytes when the rounded ones would look the same although
 * they differ (145 092 B and 145 101 B are both "145,1 KB").
 */
export function sizes(device: WhyVersion | null, server: WhyVersion | null) {
  const rounded = (v: WhyVersion | null) => (v ? formatBytes(v.size) : undefined);
  const exact = (v: WhyVersion | null) => (v ? `${formatCount(v.size)} B` : undefined);
  const blurred =
    device !== null &&
    server !== null &&
    device.size !== server.size &&
    rounded(device) === rounded(server);
  return blurred
    ? { device: exact(device), server: exact(server) }
    : { device: rounded(device), server: rounded(server) };
}

/** The reason for one file, in a sentence. */
export function itemText(item: WhyItem, context: Context): string {
  const device = context.device.name;
  const author = authorName(item.server?.changedBy ?? null, context.devices);
  const here = shortDate(item.device?.modified ?? null);
  const there = shortDate(item.server?.modified ?? null);
  switch (item.reason) {
    case "keptLocal":
      return item.newer === "server"
        ? m.why_item_kept_older({ device, here, author, there })
        : m.why_item_kept_newer({ device, here, author, there });
    case "localDeleted":
      return m.why_item_local_deleted({ device });
    case "localOnly":
      return m.why_item_local_only({ device });
    case "transferring":
      return m.why_item_transferring({ device });
    case "waiting":
      return context.device.online
        ? m.why_item_waiting({ device })
        : m.why_item_waiting_offline({ device });
    case "deletePending":
      return m.why_item_delete_pending({ device, author });
    case "updating":
      return m.why_item_updating({ device });
    case "ignored":
      return m.why_item_ignored({ device });
    case "failed":
      return failureText(item, device);
  }
}

function failureText(item: WhyItem, device: string): string {
  if (item.failure === "noPermission") return m.why_item_no_permission({ device });
  if (item.failure === "noSpace") return m.why_item_no_space({ device });
  return m.why_item_failed({ device, message: item.message ?? "" });
}

/** The answer in one sentence, and what to do. */
export function summarize(why: Why, context: Context): Summary {
  const device = context.device.name;
  const notes = summaryNotes(why, context);
  const failed = why.items.filter((i) => i.reason === "failed");
  if (failed.length > 0) return { ...failedSummary(failed, device), actions: [], notes };
  const kept = count(why.items, "keptLocal", "localDeleted");
  if (kept > 0) return { ...keptSummary(why, device), notes };
  const last = why.source === "server" ? context.lastKnown : undefined;
  if (last && last.count > 0) return { ...lastKnownSummary(last, device), actions: [], notes };
  const ignored = count(why.items, "ignored");
  if (ignored > 0) {
    const c = formatCount(ignored);
    return {
      tone: "info",
      headline: byCount(
        ignored,
        () => m.why_ignored_one({ device }),
        () => m.why_ignored_other({ device, count: c }),
      ),
      detail: m.why_ignored_detail({ device }),
      actions: [],
      notes,
    };
  }
  return { ...runningSummary(why, context), actions: [], notes };
}

function failedSummary(failed: WhyItem[], device: string) {
  const c = formatCount(failed.length);
  const kind = failed.find((i) => i.failure !== "other")?.failure ?? "other";
  const headline = {
    noSpace: () =>
      byCount(
        failed.length,
        () => m.why_failed_no_space_one({ device }),
        () => m.why_failed_no_space_other({ device, count: c }),
      ),
    noPermission: () =>
      byCount(
        failed.length,
        () => m.why_failed_no_permission_one({ device }),
        () => m.why_failed_no_permission_other({ device, count: c }),
      ),
    other: () =>
      byCount(
        failed.length,
        () => m.why_failed_other_one({ device }),
        () => m.why_failed_other_other({ device, count: c }),
      ),
  }[kind]();
  const detail = {
    noSpace: () => m.why_failed_no_space_detail({ device }),
    noPermission: () => m.why_failed_no_permission_detail({ device }),
    other: () => m.why_failed_other_detail(),
  }[kind]();
  return { tone: "warn" as const, headline, detail };
}

/**
 * Local changes on a device that only receives: they stay until someone decides. Keeping the
 * device's version is recommended when it is the newer one everywhere and nothing was deleted
 * there; otherwise the server's, which also brings deleted files back.
 */
function keptSummary(why: Why, device: string) {
  const changed = why.items.filter((i) => i.reason === "keptLocal");
  const deleted = count(why.items, "localDeleted");
  const [first] = changed;
  const headline =
    changed.length === 1 && first && deleted === 0
      ? m.why_kept_one({ device, file: fileName(first.path) })
      : changed.length > 0
        ? m.why_kept_other({ device, count: formatCount(changed.length + deleted) })
        : byCount(
            deleted,
            () => m.why_deleted_one({ device }),
            () => m.why_deleted_other({ device, count: formatCount(deleted) }),
          );
  const deviceNewer = changed.length > 0 && changed.every((i) => i.newer !== "server");
  const actions: Action[] = !why.canRevert
    ? ["keepDevice"]
    : deviceNewer && deleted === 0
      ? ["keepDevice", "useServer"]
      : ["useServer", "keepDevice"];
  return {
    tone: "warn" as const,
    headline,
    detail: m.why_kept_detail({ device }),
    actions,
  };
}

/**
 * A device that is offline cannot be asked, and the server counts its own changes as missing
 * like any download; what the device last reported still tells them apart.
 */
function lastKnownSummary(last: { count: number; at: number }, device: string) {
  const when = ago(last.at, nowSeconds());
  return {
    tone: "warn" as const,
    headline: byCount(
      last.count,
      () => m.why_last_known_one({ device, ago: when }),
      () => m.why_last_known_other({ device, ago: when, count: formatCount(last.count) }),
    ),
    detail: m.why_last_known_detail({ device }),
  };
}

/** Nothing stuck: what runs by itself. */
function runningSummary(why: Why, context: Context) {
  const { device } = context;
  const name = device.name;
  const listed = count(why.items, "transferring", "waiting");
  // A cut list names only some; the server's count has them all.
  const moving = why.truncated ? Math.max(listed, context.missing) : listed;
  const deletes = count(why.items, "deletePending");
  const c = formatCount(moving);
  if (moving > 0 && !device.online) {
    return {
      tone: "info" as const,
      headline: byCount(
        moving,
        () => m.why_offline_one({ device: name }),
        () => m.why_offline_other({ device: name, count: c }),
      ),
      detail: m.why_nothing_to_do_offline({ device: name }),
    };
  }
  if (moving > 0) {
    return {
      tone: "info" as const,
      headline: byCount(
        moving,
        () => m.why_moving_one({ device: name }),
        () => m.why_moving_other({ device: name, count: c }),
      ),
      detail: m.why_nothing_to_do(),
    };
  }
  if (deletes > 0) {
    return {
      tone: "info" as const,
      headline: byCount(
        deletes,
        () => m.why_deletes_one({ device: name }),
        () => m.why_deletes_other({ device: name, count: formatCount(deletes) }),
      ),
      detail: m.why_nothing_to_do(),
    };
  }
  const settling = count(why.items, "updating") > 0;
  return {
    tone: "ok" as const,
    headline: settling ? m.why_settling({ device: name }) : m.why_complete({ device: name }),
    detail: m.why_nothing_to_do(),
  };
}

/** Why the view may be incomplete; the totals below name everything else. */
function summaryNotes(why: Why, context: Context): string[] {
  const device = context.device.name;
  const source =
    why.source === "device"
      ? undefined
      : why.deviceError
        ? m.why_note_no_answer({ device, error: why.deviceError })
        : context.device.online
          ? m.why_note_old_agent({ device })
          : m.why_note_offline({ device });
  const notes: (string | undefined)[] = [source, why.truncated ? cutNote(why, context) : undefined];
  return notes.filter((note): note is string => note !== undefined);
}

/** How many files a cut list shows of how many, and whether "load more" brings the rest. */
function cutNote(why: Why, context: Context): string {
  const listed = why.items.length;
  const counts = {
    listed: formatCount(listed),
    total: formatCount(Math.max(listed, context.missing)),
  };
  return context.canLoadMore === false
    ? m.why_note_truncated_max(counts)
    : m.why_note_truncated(counts);
}

/** The button for an action. */
export function actionLabel(action: Action, device: string): string {
  return action === "keepDevice" ? m.why_action_keep_device({ device }) : m.why_action_use_server();
}

/** The confirming button, which names what is about to change. */
export function confirmLabel(action: Action, why: Why, context: Context): string {
  if (action === "keepDevice") return m.why_confirm_keep_device({ device: context.device.name });
  const total = ownChanges(why, context);
  return byCount(total, m.why_confirm_use_server_one, () =>
    m.why_confirm_use_server_other({ count: formatCount(total) }),
  );
}

/** Every change of the device's own a revert takes back, also beyond the listed ones. */
const ownChanges = (why: Why, context: Context) =>
  Math.max(context.localChanges, count(why.items, "keptLocal", "localDeleted", "localOnly"));

/** What an action does, in one or two sentences, shown before it runs. */
export function actionConsequence(action: Action, why: Why, context: Context): string {
  const device = context.device.name;
  if (action === "useServer") {
    const total = ownChanges(why, context);
    const only = count(why.items, "localOnly");
    const main = byCount(
      total,
      () => m.why_use_server_one({ device }),
      () => m.why_use_server_other({ device, count: formatCount(total) }),
    );
    return only > 0 ? `${main} ${m.why_use_server_local_only({ device })}` : main;
  }
  const older = why.items.filter((i) => i.reason === "keptLocal" && i.newer === "server").length;
  const deleted = count(why.items, "localDeleted");
  return [
    m.why_keep_device({ device }),
    older > 0 ? m.why_keep_device_older({ device, count: formatCount(older) }) : undefined,
    deleted > 0 ? m.why_keep_device_deleted({ device }) : undefined,
  ]
    .filter(Boolean)
    .join(" ");
}

/** Whether a device's cell should offer "why": below 100 % or holding changes of its own. */
export function hasReason(percent: number | undefined, localChanges: number): boolean {
  return (percent !== undefined && percent < 100) || localChanges > 0;
}
