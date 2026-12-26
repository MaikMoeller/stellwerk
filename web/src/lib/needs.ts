import type { Device, Folder, Live, Overview, WaitingDevice } from "../api/types";
import { agentOutdated } from "./devices";
import { folderErrors, unwatched } from "./live";
import { knockAsWaiting, openInvitations } from "./phones";
import { deviceById, folderById } from "./share-index";

/** Something on the overview only the person can settle, one row each in „Braucht dich“. */
export type Need =
  | { kind: "space"; freeBytes: number }
  /** All conflicts of a folder: they are settled together on its page. */
  | { kind: "conflict"; folder: Folder; files: string[] }
  | { kind: "waiting"; device: WaitingDevice }
  | { kind: "error"; folder: Folder; deviceId: string | null; device: string; message: string }
  /** About the device as a whole, or a folder it should not have any more. */
  | { kind: "device"; device: Device; message: string }
  | { kind: "unwatched"; folder: Folder; deviceId: string | null; device: string; message: string }
  | { kind: "kept"; folder: Folder; device: Device }
  | { kind: "invitation"; folder: Folder; device: Device }
  | { kind: "never"; device: Device }
  | { kind: "updates"; devices: Device[] };

/**
 * Devices that only receive and keep changes of their own in a folder that the others lack:
 * they stay below 100 % until someone decides which version counts. Files only such a device
 * has count for nothing, so only `localChangesOnHub` matters.
 */
function kept(overview: Overview, live: Live | undefined) {
  return overview.shares
    .filter((s) => s.mode === "receiveOnly")
    .flatMap((share) => {
      const folder = folderById(overview, share.folderId);
      const device = deviceById(overview.devices, share.deviceId);
      const status = live?.devices[share.deviceId]?.folders[share.folderId];
      if (!folder || !device?.approved || !status) return [];
      const changes = status.localChangesOnHub ?? status.localChanges ?? 0;
      return changes > 0 ? [{ kind: "kept" as const, folder, device }] : [];
    });
}

/** Devices that are online and could not apply something that is not about one of their folders. */
function stuckDevices(overview: Overview, live: Live | undefined) {
  return overview.devices
    .filter((device) => device.approved && device.online)
    .flatMap((device) => {
      const open = live?.applyErrors?.[device.id];
      const message = open?.device ?? open?.other;
      return message ? [{ kind: "device" as const, device, message }] : [];
    });
}

/** Folders offered to a phone that nobody accepted in the app yet. */
function invitations(overview: Overview, live: Live | undefined) {
  return openInvitations(overview.devices, live, overview.shares).flatMap(
    ({ device, folderId }) => {
      const folder = folderById(overview, folderId);
      return folder ? [{ kind: "invitation" as const, folder, device }] : [];
    },
  );
}

/**
 * A server running out of space first, as it stops everything; then conflicts (a choice is open), then devices waiting for approval (agents in the LAN and
 * phones that knocked at the hub), errors, folders whose changes are noticed late, local changes on devices that only receive, open
 * invitations on phones, devices whose agent never signed in, and last the agents older than
 * the Zentrale, together. A device that is only offline is not here: nothing to settle, the
 * status line names it.
 */
export function needs(overview: Overview, live: Live | undefined): Need[] {
  const conflicts = overview.folders.flatMap((folder) => {
    // A file changed on three devices has two copies, and is still one file to settle.
    const files = [...new Set((live?.conflicts[folder.id] ?? []).map((c) => c.original))];
    return files.length > 0 ? [{ kind: "conflict" as const, folder, files }] : [];
  });
  const waiting = [...(live?.waiting ?? []), ...(live?.pending ?? []).map(knockAsWaiting)].map(
    (device) => ({ kind: "waiting" as const, device }),
  );
  const errors = overview.folders.flatMap((folder) =>
    folderErrors(overview, live, folder.id)
      // Once for the device ([`stuckDevices`]), not for each of its folders.
      .filter((error) => !error.whole)
      .map(({ whole: _, ...error }) => ({ kind: "error" as const, folder, ...error })),
  );
  const late = overview.folders.flatMap((folder) =>
    unwatched(overview, live, folder.id).map((found) => ({
      kind: "unwatched" as const,
      folder,
      ...found,
    })),
  );
  // Created, but its agent never signed in: it waits for the install on the device.
  const never = overview.devices
    .filter((d) => d.approved && d.managed && !d.online && d.lastSeen === null)
    .map((device) => ({ kind: "never" as const, device }));
  // One row for all of them: „Alle aktualisieren“ on the devices page settles them together.
  const outdated = overview.devices.filter((d) => d.approved && agentOutdated(d, overview.version));
  const updates = outdated.length > 0 ? [{ kind: "updates" as const, devices: outdated }] : [];
  const { freeBytes, lowSpace } = overview.hub;
  const space = lowSpace && freeBytes !== null ? [{ kind: "space" as const, freeBytes }] : [];
  return [
    ...space,
    ...conflicts,
    ...waiting,
    ...errors,
    ...stuckDevices(overview, live),
    ...late,
    ...kept(overview, live),
    ...invitations(overview, live),
    ...never,
    ...updates,
  ];
}

/** Whether something is among them that should not wait: files stand still, or two versions do. */
export const urgent = (list: readonly Need[]): boolean =>
  list.some(
    ({ kind }) => kind === "space" || kind === "conflict" || kind === "error" || kind === "device",
  );

/** A key that stays the same for the same case while the list changes around it. */
export function needKey(need: Need): string {
  switch (need.kind) {
    case "space":
      return "space";
    case "conflict":
      return `conflict-${need.folder.id}`;
    case "waiting":
      return `waiting-${need.device.fingerprint}`;
    case "error":
      return `error-${need.folder.id}-${need.deviceId ?? "hub"}`;
    case "device":
      return `device-${need.device.id}`;
    case "unwatched":
      return `unwatched-${need.folder.id}-${need.deviceId ?? "hub"}`;
    case "kept":
      return `kept-${need.folder.id}-${need.device.id}`;
    case "invitation":
      return `invitation-${need.folder.id}-${need.device.id}`;
    case "never":
      return `never-${need.device.id}`;
    case "updates":
      return "updates";
  }
}
