import type { Conflict, Device, Folder, Live, Overview, WaitingDevice } from "../api/types";
import { agentOutdated } from "./devices";
import { folderErrors } from "./live";

/** Something on the overview only the person can settle, one row each in „Braucht dich“. */
export type Need =
  | { kind: "conflict"; folder: Folder; conflict: Conflict }
  | { kind: "waiting"; device: WaitingDevice }
  | { kind: "error"; folder: Folder; deviceId: string | null; device: string; message: string }
  | { kind: "never"; device: Device }
  | { kind: "updates"; devices: Device[] };

/**
 * Conflicts first (a choice is open), then devices waiting for approval, errors, devices whose
 * agent never signed in, and last the agents older than the Zentrale, together. A device that is
 * only offline is not here: nothing to settle, the status line names it.
 */
export function needs(overview: Overview, live: Live | undefined): Need[] {
  const conflicts = overview.folders.flatMap((folder) =>
    (live?.conflicts[folder.id] ?? []).map((conflict) => ({
      kind: "conflict" as const,
      folder,
      conflict,
    })),
  );
  const waiting = (live?.waiting ?? []).map((device) => ({ kind: "waiting" as const, device }));
  const errors = overview.folders.flatMap((folder) =>
    folderErrors(overview, live, folder.id).map((error) => ({
      kind: "error" as const,
      folder,
      ...error,
    })),
  );
  // Created, but its agent never signed in: it waits for the install on the device.
  const never = overview.devices
    .filter((d) => d.approved && !d.online && d.lastSeen === null)
    .map((device) => ({ kind: "never" as const, device }));
  // One row for all of them: „Alle aktualisieren“ on the devices page settles them together.
  const outdated = overview.devices.filter((d) => d.approved && agentOutdated(d, overview.version));
  const updates = outdated.length > 0 ? [{ kind: "updates" as const, devices: outdated }] : [];
  return [...conflicts, ...waiting, ...errors, ...never, ...updates];
}

/** A key that stays the same for the same case while the list changes around it. */
export function needKey(need: Need): string {
  switch (need.kind) {
    case "conflict":
      return `conflict-${need.folder.id}-${need.conflict.path}`;
    case "waiting":
      return `waiting-${need.device.fingerprint}`;
    case "error":
      return `error-${need.folder.id}-${need.deviceId ?? "hub"}`;
    case "never":
      return `never-${need.device.id}`;
    case "updates":
      return "updates";
  }
}
