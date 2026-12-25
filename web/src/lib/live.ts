import type { Device, Live, Overview } from "../api/types";
import { m } from "../paraglide/messages.js";
import { ago, nowSeconds } from "./format";
import { byCount, intlLocale } from "./i18n";
import { isWaiting } from "./matrix";
import { invitation, invitationText, openInvitations } from "./phones";
import {
  type Failure,
  failure,
  hubMissing,
  hubReports,
  keepsOwn,
  standing,
  syncProgress,
} from "./progress";
import { sharesOfDevice, sharesOfFolder } from "./share-index";

export { completion, keepsOwn, syncProgress } from "./progress";

// What the live state means for a folder or a device, in the UI's words. Pure functions.

export type Tone = "neutral" | "ok" | "info" | "warn";
export type Badge = { tone: Tone; text: string };

export const formatCount = (n: number) => new Intl.NumberFormat(intlLocale()).format(n);

/** "18,4 GB", "512 KB", "0 B". */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  // Compare what will be shown: 999 990 B rounds to "1.000 KB", which reads as "1 MB".
  const shown = (v: number) => Math.round(v * 10) / 10;
  while (shown(value) >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit++;
  }
  const decimal = new Intl.NumberFormat(intlLocale(), { maximumFractionDigits: 1 });
  return `${unit === 0 ? value : decimal.format(value)} ${units[unit]}`;
}

/** Devices holding the folder; a blocked device keeps its shares but gets nothing. */
export function holders(overview: Overview, folderId: string): Device[] {
  const ids = new Set(sharesOfFolder(overview, folderId).map((s) => s.deviceId));
  return overview.devices.filter((d) => d.approved && ids.has(d.id));
}

/** How many folders a device gets: none while it is blocked. */
export function deviceFolderCount(overview: Overview, device: Device): number {
  return device.approved ? sharesOfDevice(overview, device.id).length : 0;
}

/** "folder path missing" as Syncthing says it, or how many files it could not write. */
export function failureText({ error, files }: Failure): string {
  if (error) return error;
  // Stopped without a word about why, and no file named.
  if (files === 0) return m.error_folder_stopped();
  return byCount(files, m.error_files_failed_one, () =>
    m.error_files_failed_other({ count: formatCount(files) }),
  );
}

/** What is wrong with a folder on a device now; an old report of an offline one says nothing. */
export const deviceFailure = (live: Live | undefined, folderId: string, device: Device) =>
  device.online ? failure(live?.devices[device.id]?.folders[folderId]) : undefined;

/** Errors in a folder anywhere: on the hub (`deviceId` null) or on a device. */
export function folderErrors(overview: Overview, live: Live | undefined, folderId: string) {
  return [
    { deviceId: null, device: m.server(), failed: failure(live?.hub.folders[folderId]) },
    ...holders(overview, folderId).map((device) => ({
      deviceId: device.id,
      device: device.name,
      failed: deviceFailure(live, folderId, device),
    })),
  ].flatMap(({ deviceId, device, failed }) =>
    failed ? [{ deviceId, device, message: failureText(failed) }] : [],
  );
}

/** Where Syncthing cannot watch a folder and finds changes late; an error there says more. */
export function unwatched(overview: Overview, live: Live | undefined, folderId: string) {
  const online = holders(overview, folderId).filter((device) => device.online);
  return [
    { deviceId: null, device: m.server(), status: live?.hub.folders[folderId] },
    ...online.map((device) => ({
      deviceId: device.id,
      device: device.name,
      status: live?.devices[device.id]?.folders[folderId],
    })),
  ].flatMap(({ deviceId, device, status }) =>
    status?.watchError && !status.error ? [{ deviceId, device, message: status.watchError }] : [],
  );
}

/**
 * What still runs in a folder: a device receiving, the hub at work or lacking files, a device that
 * has not taken the folder yet.
 */
function runningBadge(
  live: Live,
  folderId: string,
  online: readonly Device[],
  revision: number,
): Badge | undefined {
  const percents = online
    .map((d) => syncProgress(live, folderId, d.id)?.percent ?? 100)
    .filter((p) => p < 100);
  if (percents.length > 0) {
    const percent = Math.floor(Math.min(...percents));
    return { tone: "info", text: m.badge_running_percent({ percent }) };
  }
  const hub = live.hub.folders[folderId];
  if (hub && ["syncing", "scanning", "waiting"].includes(hub.state)) {
    return { tone: "info", text: m.badge_running() };
  }
  const missing = hubMissing(hub);
  if (missing > 0) return { tone: "info", text: hubMissingText(missing) };
  const taking = online.filter((d) => standing(live, folderId, d, revision) === "setup");
  if (hub && taking.length === 0) return undefined;
  const onlyPhones = taking.length > 0 && taking.every((d) => !d.managed);
  return { tone: "info", text: onlyPhones ? m.device_state_invited() : m.badge_setup() };
}

/** "Dem Server fehlen 5 Dateien". */
export const hubMissingText = (missing: number) =>
  byCount(missing, m.badge_hub_missing_one, () =>
    m.badge_hub_missing_other({ count: formatCount(missing) }),
  );

/**
 * Whether a device that is offline lacks something of the folder, as far as anyone knows. Not that
 * it has yet to hear of the current revision: that may be about any other folder.
 */
const isBehind = (overview: Overview, live: Live, folderId: string, device: Device) =>
  standing(live, folderId, device, overview.revision) !== "known" ||
  // Below 100 % with nothing to fetch, deletions are left.
  (syncProgress(live, folderId, device.id)?.percent ?? 100) < 100;

/**
 * The badge next to a folder: conflicts, error, a device keeping its own version, running with
 * the lowest progress, devices that are offline and behind, in sync. „In sync“ only when the hub
 * and every device are known to have everything.
 */
export function folderBadge(overview: Overview, live: Live | undefined, folderId: string): Badge {
  if (!live) return { tone: "neutral", text: "…" };
  const conflicts = live.conflicts[folderId]?.length ?? 0;
  if (conflicts > 0) {
    return {
      tone: "warn",
      text: byCount(conflicts, m.badge_conflicts_one, () =>
        m.badge_conflicts_other({ count: conflicts }),
      ),
    };
  }
  if (folderErrors(overview, live, folderId).length > 0) {
    return { tone: "warn", text: m.badge_error() };
  }
  const receiving = sharesOfFolder(overview, folderId).filter((s) => s.mode === "receiveOnly");
  if (receiving.some((s) => keepsOwn(live, folderId, s.deviceId))) {
    return { tone: "warn", text: m.badge_own_version() };
  }
  if (!hubReports(live) || live.hub.folders[folderId]?.state === "unknown") {
    return { tone: "neutral", text: m.state_unknown() };
  }
  const devices = holders(overview, folderId);
  const running = runningBadge(
    live,
    folderId,
    devices.filter((d) => d.online),
    overview.revision,
  );
  if (running) return running;
  if (devices.length === 0) return { tone: "neutral", text: m.badge_server_only() };
  const behind = devices.filter((d) => !d.online && isBehind(overview, live, folderId, d)).length;
  if (behind > 0) {
    const text = byCount(behind, m.badge_behind_one, () => m.badge_behind_other({ count: behind }));
    return { tone: "neutral", text };
  }
  return { tone: "ok", text: m.badge_in_sync() };
}

/** "48.210 Dateien · 18,4 GB" from the hub, which has every folder in full. */
export function folderSize(live: Live | undefined, folderId: string): string | undefined {
  const hub = live?.hub.folders[folderId];
  if (!hub) return undefined;
  const size = formatBytes(hub.globalBytes);
  return byCount(
    hub.globalFiles,
    () => m.folder_size_one({ size }),
    () => m.folder_size_other({ count: formatCount(hub.globalFiles), size }),
  );
}

/** The line under a folder's name: its size from the hub, else on how many devices it is. */
export function folderSubline(overview: Overview, live: Live | undefined, folderId: string) {
  const count = holders(overview, folderId).length;
  return (
    folderSize(live, folderId) ??
    byCount(count, m.matrix_on_devices_one, () => m.matrix_on_devices_other({ count }))
  );
}

/** Changes the hub holds for a device that it does not have yet, over all its folders. */
export function waitingChanges(overview: Overview, live: Live | undefined, deviceId: string) {
  return sharesOfDevice(overview, deviceId).reduce(
    (sum, s) => sum + (syncProgress(live, s.folderId, deviceId)?.missing ?? 0),
    0,
  );
}

/** Lowest progress of a device over its folders, `undefined` when all are complete. */
export function deviceProgress(overview: Overview, live: Live | undefined, deviceId: string) {
  const percents = sharesOfDevice(overview, deviceId)
    .map((s) => syncProgress(live, s.folderId, deviceId)?.percent ?? 100)
    .filter((p) => p < 100);
  return percents.length > 0 ? Math.floor(Math.min(...percents)) : undefined;
}

/** "1.903 lokale Änderungen", `undefined` without any. */
function localChangesText(count: number) {
  if (count === 0) return undefined;
  return byCount(count, m.local_changes_one, () =>
    m.local_changes_other({ count: formatCount(count) }),
  );
}

/** A status line with the local changes, which are no reason to call a device unfinished. */
const inSyncWith = (inSync: string, local: string | undefined) =>
  local ? `${inSync}, ${local}` : inSync;
const loadingWith = (loading: string, local: string | undefined) =>
  local ? `${loading} · ${local}` : loading;

/** "2 Ordner werden eingerichtet": the device has not taken them yet. */
const setupText = (count: number) =>
  byCount(count, m.device_setup_one, () => m.device_setup_other({ count }));

/** "…" until the state is loaded, then "unknown" as long as the server does not know it either. */
export const unknownText = (live: Live | undefined) => (live ? m.state_unknown() : "…");

/** The second line of a device's status. */
export function deviceSummary(overview: Overview, live: Live | undefined, device: Device): string {
  if (!device.approved) return m.device_gets_no_folders();
  const invited = openInvitations([device], live, overview.shares).length;
  if (invited > 0) {
    return byCount(invited, m.phone_invitations_one, () =>
      m.phone_invitations_other({ count: invited }),
    );
  }
  const shares = sharesOfDevice(overview, device.id);
  const unclear = shares.filter(
    (s) => standing(live, s.folderId, device, overview.revision) !== "known",
  ).length;
  const unknown = shares.some(
    (s) => standing(live, s.folderId, device, overview.revision) === "unknown",
  );
  const waiting = waitingChanges(overview, live, device.id);
  const count = formatCount(waiting);
  if (!device.online) {
    if (waiting === 0) {
      if (unknown) return unknownText(live);
      const deletions = deviceProgress(overview, live, device.id) !== undefined;
      return deletions ? m.device_deletions_waiting() : m.device_all_on_server();
    }
    return byCount(waiting, m.device_waiting_one, () => m.device_waiting_other({ count }));
  }
  const percent = deviceProgress(overview, live, device.id);
  const local = localChangesText(
    shares.reduce(
      (sum, s) => sum + (syncProgress(live, s.folderId, device.id)?.localChanges ?? 0),
      0,
    ),
  );
  // Below 100 % with nothing to fetch: only deletions are left, which is not "loading 0".
  if (percent === undefined || waiting === 0) {
    if (unknown) return unknownText(live);
    if (unclear > 0) return setupText(unclear);
    if (shares.some((s) => deviceFailure(live, s.folderId, device))) return m.device_not_in_sync();
    return inSyncWith(m.device_in_sync(), local);
  }
  return loadingWith(
    byCount(
      waiting,
      () => m.device_loading_one({ percent }),
      () => m.device_loading_other({ count, percent }),
    ),
    local,
  );
}

/**
 * "Keeps 1 file of its own", or for a device that is offline the last it reported ("Offline ·
 * 2 hours ago: 1 file of its own"): nothing that would end by itself, so never "in sync".
 */
function keptText(live: Live | undefined, folderId: string, device: Device): string | undefined {
  const reported = live?.devices[device.id];
  const own = reported?.folders[folderId];
  const count = own?.localChangesOnHub ?? own?.localChanges ?? 0;
  if (!reported || count === 0) return undefined;
  const c = formatCount(count);
  if (device.online) {
    return byCount(count, m.share_kept_one, () => m.share_kept_other({ count: c }));
  }
  const when = ago(reported.at, nowSeconds());
  return byCount(
    count,
    () => m.share_offline_kept_one({ ago: when }),
    () => m.share_offline_kept_other({ ago: when, count: c }),
  );
}

/** One device's progress in this folder, from the hub's view of it. */
export function shareStatus(
  device: Device,
  live: Live | undefined,
  folderId: string,
  revision: number,
) {
  if (!device.managed) {
    const open = invitationText(invitation(live, folderId, device.id), device.online);
    if (open) return open;
  }
  const done = syncProgress(live, folderId, device.id);
  const missing = done?.missing ?? 0;
  const count = formatCount(missing);
  const kept = keptText(live, folderId, device);
  if (!device.online) {
    if (kept) return kept;
    if (missing > 0) {
      return byCount(missing, m.share_offline_waiting_one, () =>
        m.share_offline_waiting_other({ count }),
      );
    }
    if (done && done.percent < 100) return m.share_offline_deletions();
    if (isWaiting(device, revision)) return m.share_waiting_online();
    if (standing(live, folderId, device, revision) !== "known") {
      return live ? m.share_offline_unknown() : "…";
    }
    return m.share_offline_complete();
  }
  const failed = deviceFailure(live, folderId, device);
  if (failed) return m.share_error({ error: failureText(failed) });
  // As in deviceSummary: below 100 % with nothing to fetch means only deletions are left.
  const local = localChangesText(done?.localChanges ?? 0);
  if (done && done.percent < 100 && missing > 0) {
    const percent = Math.floor(done.percent);
    return loadingWith(
      byCount(
        missing,
        () => m.share_loading_one({ percent }),
        () => m.share_loading_other({ count, percent }),
      ),
      local,
    );
  }
  const state = standing(live, folderId, device, revision);
  if (state === "unknown") return unknownText(live);
  if (state === "setup") return m.share_setup();
  // Nothing to fetch, but changes of its own the others lack: not "in sync".
  return kept ?? inSyncWith(m.share_in_sync(), local);
}
