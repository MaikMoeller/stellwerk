import type { Author, Device, FolderView, Live, Why, WhyItem, WhyVersion } from "../api/types";
import { m } from "../paraglide/messages.js";
import { since } from "./format";
import { byCount, intlLocale } from "./i18n";
import { formatBytes, formatCount } from "./live";
import type { Sign } from "./sync-files";

// Was die Seite der nicht synchronen Dateien sagt, in Alltagssprache: der Grund je Datei, was für
// das ganze Gerät gilt und was eine Aktion bewirkt. Reine Funktionen über die Antwort von
// `GET /api/folders/{id}/devices/{device}/why` (crates/zentrale/src/why.rs).

/** What the person can do about local changes on a device that only receives. */
export type Action = "useDevice" | "useServer";

/** The file name without its directories. */
export const fileName = (path: string) => path.split("/").pop() ?? path;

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

/** What a sign means, as the legend says it. */
export function signLabel(sign: Sign): string {
  return {
    different: m.files_sign_different,
    coming: m.files_sign_coming,
    gone: m.files_sign_gone,
    failed: m.files_sign_failed,
    conflict: m.files_sign_conflict,
  }[sign]();
}

/** The words after the number in the summary: "2.000 kommen noch". */
export function countLabel(sign: Sign, count: number): string {
  switch (sign) {
    case "different":
      return m.files_count_different();
    case "coming":
      return byCount(count, m.files_count_coming_one, m.files_count_coming_other);
    case "gone":
      return byCount(count, m.files_count_gone_one, m.files_count_gone_other);
    case "failed":
      return m.files_sign_failed();
    case "conflict":
      return byCount(count, m.files_sign_conflict, m.files_count_conflict_other);
  }
}

/** The reason for one file, in a few words. */
export function reasonText(item: WhyItem, device: Device, devices: readonly Device[]): string {
  const name = device.name;
  switch (item.reason) {
    case "keptLocal":
      return m.files_reason_changed({ device: name });
    case "localDeleted":
      return m.files_reason_deleted({ device: name });
    case "localOnly":
      return m.files_reason_only_here({ device: name });
    case "transferring":
      return m.files_reason_transferring();
    case "waiting":
      return device.online
        ? m.files_reason_waiting()
        : m.files_reason_waiting_offline({ device: name });
    case "deletePending":
      return m.files_reason_delete_pending({
        device: name,
        author: authorName(item.server?.changedBy ?? null, devices),
      });
    case "updating":
      return m.files_reason_updating({ device: name });
    case "ignored":
      return m.files_reason_ignored({ device: name });
    case "failed":
      return failureText(item, name);
  }
}

function failureText(item: WhyItem, device: string): string {
  if (item.failure === "noPermission") return m.files_reason_no_permission({ device });
  if (item.failure === "noSpace") return m.files_reason_no_space({ device });
  return m.files_reason_failed({ device, message: item.message ?? "" });
}

/** What the box of a side says when it holds no version of the file. */
export function missingText(item: WhyItem, side: "server" | "device"): string {
  if (side === "server") return m.files_version_none();
  // Zu löschen ist nur, was es dort noch gibt, auch wenn das Löschen fehlschlug.
  const deleting = item.reason === "failed" && item.server?.deleted;
  if (item.reason === "deletePending" || deleting) return m.files_version_still_there();
  // Von einer Datei, die unterwegs ist, kennt die Antwort den Stand auf dem Gerät nicht immer.
  const pending = ["transferring", "waiting", "failed"].includes(item.reason);
  return pending ? m.files_version_not_yet() : m.files_version_none();
}

/** What holds for the whole device, once above the files: offline, too old to ask, stopped. */
export function deviceNotes(
  why: Why,
  device: Device,
  own: FolderView | undefined,
  now: number,
): string[] {
  const notes = [
    why.source === "server" ? serverViewText(why, device, now) : undefined,
    // Ohne Antwort des Geräts hält der Server dessen eigene Änderungen für Dateien, die noch
    // kommen, und kennt die nicht, die es nur dort gibt. Die letzte Meldung nennt sie.
    why.source === "server"
      ? lastKnownText(own?.localChangesOnHub || own?.localChanges || 0)
      : undefined,
    device.online && own?.error ? m.share_error({ error: own.error }) : undefined,
  ];
  return notes.filter((note) => note !== undefined);
}

/** Whether no files mean "in sync": not if the folder stopped or own changes are only reported. */
export function allSynced(why: Why, device: Device, own: FolderView | undefined): boolean {
  if (device.online && own?.error) return false;
  return why.source === "device" || (own?.localChanges ?? 0) === 0;
}

function serverViewText(why: Why, device: Device, now: number): string {
  const name = device.name;
  if (!device.online) {
    return device.lastSeen === null
      ? m.files_note_offline({ device: name })
      : m.files_note_offline_for({ device: name, since: since(now - device.lastSeen) });
  }
  if (!device.managed) return m.files_note_phone({ device: name });
  if (why.deviceError) return m.files_note_no_answer({ device: name });
  return m.files_note_old_agent({ device: name });
}

const lastKnownText = (count: number) =>
  count > 0
    ? byCount(count, m.files_note_own_one, () =>
        m.files_note_own_other({ count: formatCount(count) }),
      )
    : undefined;

const OWN_REASONS: WhyItem["reason"][] = ["keptLocal", "localDeleted", "localOnly"];

/** What can be done about a file: only for a device's own change, and what the device can do. */
export function actionsFor(item: WhyItem, why: Why): Action[] {
  if (why.mode !== "receiveOnly" || !OWN_REASONS.includes(item.reason)) return [];
  return why.canRevert ? ["useDevice", "useServer"] : ["useDevice"];
}

/** The button for an action. */
export const actionLabel = (action: Action) =>
  action === "useDevice" ? m.files_use_device() : m.files_use_server();

/** The confirming button. */
export const confirmLabel = (action: Action) =>
  action === "useDevice" ? m.files_use_device_yes() : m.files_use_server_yes();

/** What was done. */
export const doneText = (action: Action, device: string) =>
  action === "useDevice"
    ? m.files_use_device_done({ device })
    : m.files_use_server_done({ device });

/** Every change of the device's own in a folder, also beyond the listed ones. */
export const ownChanges = (why: Why, live: Live | undefined, folderId: string, deviceId: string) =>
  Math.max(
    live?.devices[deviceId]?.folders[folderId]?.localChanges ?? 0,
    why.items.filter((i) => OWN_REASONS.includes(i.reason)).length,
  );

/** What an action does, asked before it runs: how many files, then two or three sentences. */
export function consequence(action: Action, why: Why, device: string, files: number): string {
  const count = (reason: WhyItem["reason"]) => why.items.filter((i) => i.reason === reason).length;
  const affected = byCount(files, m.files_affected_one, () =>
    m.files_affected_other({ count: formatCount(files) }),
  );
  if (action === "useServer") {
    return [
      affected,
      m.files_use_server_text({ device }),
      count("localOnly") > 0 ? m.files_use_server_only_here({ device }) : undefined,
    ]
      .filter(Boolean)
      .join(" ");
  }
  const older = why.items.filter((i) => i.reason === "keptLocal" && i.newer === "server").length;
  return [
    affected,
    m.files_use_device_text({ device }),
    older > 0
      ? byCount(older, m.files_use_device_older_one, () =>
          m.files_use_device_older_other({ count: formatCount(older) }),
        )
      : count("keptLocal") > 0
        ? m.files_use_device_copy()
        : undefined,
    count("localDeleted") > 0 ? m.files_use_device_deleted({ device }) : undefined,
  ]
    .filter(Boolean)
    .join(" ");
}

/** Whether a device's cell leads to its files: below 100 % or holding changes of its own. */
export function hasReason(percent: number | undefined, localChanges: number): boolean {
  return (percent !== undefined && percent < 100) || localChanges > 0;
}
