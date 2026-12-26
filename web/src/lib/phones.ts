import type { Device, Live, Mode, PendingPhone, ShareState, WaitingDevice } from "../api/types";
import { m } from "../paraglide/messages.js";
import { deviceById } from "./share-index";

// Phones with Syncthing-Fork and no Stellwerk agent: the Zentrale only steers the hub, the phone
// takes each folder as an invitation in its app. Pure functions.

/** Where Syncthing-Fork comes from (researchxxl/syncthing-android, the maintained fork). */
export const SYNCTHING_FORK_URL =
  "https://github.com/researchxxl/syncthing-android/releases/latest";
export const SYNCTHING_FORK_FDROID =
  "https://f-droid.org/packages/com.github.catfriend1.syncthingfork";

/**
 * The first two blocks of a Syncthing ID (`P56IOI7-MZJNU2Y`), what the Zentrale shows as the
 * phone's fingerprint: enough to compare with the ID the app shows.
 */
export function idStart(syncthingId: string): string {
  return syncthingId.split("-").slice(0, 2).join("-");
}

/** A knock at the hub, shaped like an agent waiting in the LAN for „Braucht dich“. */
export function knockAsWaiting(phone: PendingPhone): WaitingDevice {
  return {
    fingerprint: idStart(phone.syncthingId),
    name: phone.name || m.phone_unnamed(),
    os: "android",
    syncthingId: phone.syncthingId,
    since: phone.since,
  };
}

/** Whether the phone took the folder, from the hub's view; `undefined` while unknown. */
export function invitation(
  live: Live | undefined,
  folderId: string,
  deviceId: string,
): ShareState | undefined {
  return live?.hub.completion[folderId]?.[deviceId]?.share;
}

/**
 * The status of a folder on a phone when its invitation is the news: open, or not seen yet
 * because the phone was never connected since; `undefined` once accepted (progress then).
 */
export function invitationText(state: ShareState | undefined, online: boolean): string | undefined {
  if (state === "offered") return m.phone_invitation_open();
  if (state === "accepted") return undefined;
  return online ? undefined : m.phone_invitation_unseen();
}

/** What to pick as the folder type in Syncthing-Fork when accepting the invitation. */
export function appFolderType(mode: Mode): string {
  return {
    sendReceive: m.phone_app_type_both,
    sendOnly: m.phone_app_type_send,
    receiveOnly: m.phone_app_type_receive,
  }[mode]();
}

/** The folders offered to phones that wait for someone to accept them in the app. */
export function openInvitations(
  devices: readonly Device[],
  live: Live | undefined,
  shares: readonly { folderId: string; deviceId: string }[],
) {
  return shares.flatMap((share) => {
    const device = deviceById(devices, share.deviceId);
    if (
      !device?.approved ||
      device.managed ||
      invitation(live, share.folderId, device.id) !== "offered"
    )
      return [];
    return [{ device, folderId: share.folderId }];
  });
}
