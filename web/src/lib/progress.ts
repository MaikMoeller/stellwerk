import type { Device, FolderView, Live } from "../api/types";
import { once } from "./once";

// How far a device is with a folder, as numbers and as what is known at all. Pure functions.

/** How much of a folder a device has, from the hub's view; `undefined` if unknown. */
export function completion(live: Live | undefined, folderId: string, deviceId: string) {
  return live?.hub.completion[folderId]?.[deviceId];
}

/**
 * What a device really still has to fetch. The hub counts every item changed locally in a
 * receive-only folder as missing (not the ones only the device has, which it never heard of),
 * so a device reporting such changes corrects its numbers:
 * what it lacks itself, or what is left of the hub's count without them, whichever is more
 * (the hub may hold changes the device has not heard of yet). `undefined` if unknown.
 */
export function syncProgress(live: Live | undefined, folderId: string, deviceId: string) {
  const done = completion(live, folderId, deviceId);
  // A device that has not taken the folder yet is not behind, it has not started ([`standing`]).
  if (!done || done.share === "offered") return undefined;
  const own = live?.devices[deviceId]?.folders[folderId];
  const localChanges = own?.localChanges ?? 0;
  if (!own || localChanges === 0) {
    // 99.99 % reads as "100 %" once rounded although files are missing: never above 99 then.
    const percent = done.needItems > 0 ? Math.min(done.percent, 99) : done.percent;
    return { percent, missing: done.needItems, localChanges };
  }
  const counted = own.localChangesOnHub ?? localChanges;
  const missing = Math.max(own.needItems ?? 0, done.needItems - counted);
  if (missing === 0) return { percent: 100, missing, localChanges };
  const have = own.globalBytes > 0 ? 100 * (1 - own.needBytes / own.globalBytes) : done.percent;
  return { percent: Math.min(have, 99), missing, localChanges };
}

/**
 * What is known about a folder on a device:
 * - `unknown`: nothing, as the state is not loaded or the server has just started and not asked
 *   its Syncthing yet, or because the device was never there since it got the folder,
 * - `setup`: the device has not taken the folder yet. It passes within seconds, unless its
 *   Syncthing refuses the folder; a phone takes it when someone accepts the invitation,
 * - `known`: [`syncProgress`] says how far it is.
 */
export type Standing = "unknown" | "setup" | "known";

export function standing(
  live: Live | undefined,
  folderId: string,
  device: Device,
  revision: number,
): Standing {
  if (!live || !hubReports(live)) return "unknown";
  const share = completion(live, folderId, device.id);
  // `unknown`: not connected to the hub, and nothing about the folder ever came from it.
  const taken = share !== undefined && share.share !== "offered" && share.share !== "unknown";
  if (taken || hasEmpty(live, folderId, device, revision)) return "known";
  return device.online ? "setup" : "unknown";
}

/**
 * Whether a device that is offline took a folder without files. The hub's Syncthing forgets that when
 * the connection ends, and says `unknown`, as nothing ever came from it; the device itself
 * reported the folder, or has applied the configuration that has it. A phone does neither.
 */
function hasEmpty(live: Live, folderId: string, device: Device, revision: number): boolean {
  if (!device.managed || device.online) return false;
  const share = completion(live, folderId, device.id);
  const empty = live.hub.folders[folderId]?.globalFiles === 0 && share?.needItems === 0;
  const reported = live.devices[device.id]?.folders[folderId] !== undefined;
  return share?.share === "unknown" && empty && (reported || (device.appliedRev ?? -1) >= revision);
}

/** Whether the server has asked its Syncthing since it started. */
export const hubReports = once((live: Live): boolean => Object.keys(live.hub.folders).length > 0);

/**
 * What is wrong with a folder on the hub or a device: it stopped, files could not be written, or
 * the device could not set it up. `whole`: that is about the device, not this folder alone.
 */
export type Failure = { error: string | undefined; files: number; whole?: boolean };

export function failure(status: FolderView | undefined): Failure | undefined {
  if (!status) return undefined;
  if (status.error || status.errors > 0 || status.state === "error") {
    return { error: status.error, files: status.errors };
  }
  return undefined;
}

/**
 * What is wrong with a folder on a device now; an old report of an offline one says nothing. What
 * the device could not apply counts too: the folder may run on there, but not as configured.
 */
export function deviceFailure(
  live: Live | undefined,
  folderId: string,
  device: Device,
): Failure | undefined {
  if (!device.online) return undefined;
  const failed = failure(live?.devices[device.id]?.folders[folderId]);
  if (failed) return failed;
  const open = live?.applyErrors?.[device.id];
  const own = open?.folders[folderId];
  if (own) return { error: own, files: 0 };
  return open?.device ? { error: open.device, files: 0, whole: true } : undefined;
}

/** The files the hub lacks itself, for example while the only device that has them is offline. */
export const hubMissing = (status: FolderView | undefined): number =>
  Math.max(status?.needItems ?? 0, status?.needFiles ?? 0);

/**
 * Changes a device made itself in a folder it only receives that the others lack: they stay
 * until someone decides (files only the device has count for nothing).
 */
export function keepsOwn(live: Live | undefined, folderId: string, deviceId: string): boolean {
  const own = live?.devices[deviceId]?.folders[folderId];
  return (own?.localChangesOnHub ?? own?.localChanges ?? 0) > 0;
}
