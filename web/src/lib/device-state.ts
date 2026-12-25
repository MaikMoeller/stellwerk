import type { Device, Live, Overview } from "../api/types";
import { m } from "../paraglide/messages.js";
import { agentOutdated } from "./devices";
import { osLabel, since } from "./format";
import { byCount } from "./i18n";
import {
  deviceFailure,
  deviceProgress,
  keepsOwn,
  type Tone,
  unknownText,
  waitingChanges,
} from "./live";
import { invitation } from "./phones";
import { standing } from "./progress";
import { folderById, sharesOfDevice } from "./share-index";

// A device in one word, for its card and its line in the list: does someone have to do
// something? Pure functions, tested without React.

/** Problems first, then online, then offline: the order of the cards and the list. */
export type Rank = 0 | 1 | 2;

export type DeviceState = { tone: Tone | "danger"; text: string; rank: Rank };

/**
 * A folder on the device that needs a look: an error, changes of its own it keeps, or on a phone
 * an invitation nobody accepted in the app yet.
 */
export type FolderIssue = { folderId: string; label: string; kind: "error" | "own" | "invited" };

/** "Fehler", "eigene Fassung", "Einladung offen": what is wrong, after the folder's name. */
export const issueText = (issue: FolderIssue) =>
  ({ error: m.badge_error, own: m.device_issue_own, invited: m.device_issue_invited })[
    issue.kind
  ]();

const ISSUE_ORDER: Record<FolderIssue["kind"], number> = { error: 0, own: 1, invited: 2 };

/**
 * Folders on the device with an error, changes of its own the others lack, or an open
 * invitation; errors first, so the card leads to the worst.
 */
export function folderIssues(
  overview: Overview,
  live: Live | undefined,
  device: Device,
): FolderIssue[] {
  if (!device.approved) return [];
  return sharesOfDevice(overview, device.id)
    .flatMap((share): FolderIssue[] => {
      const folder = folderById(overview, share.folderId);
      if (!folder) return [];
      if (deviceFailure(live, folder.id, device))
        return [{ folderId: folder.id, label: folder.label, kind: "error" }];
      if (keepsOwn(live, folder.id, device.id)) {
        return [{ folderId: folder.id, label: folder.label, kind: "own" }];
      }
      // Only a phone takes a folder as an invitation in its app; an agent takes it by itself.
      if (!device.managed && invitation(live, folder.id, device.id) === "offered") {
        return [{ folderId: folder.id, label: folder.label, kind: "invited" }];
      }
      return [];
    })
    .sort((a, b) => ISSUE_ORDER[a.kind] - ISSUE_ORDER[b.kind]);
}

/** The first thing the card says, and where it sorts. */
export function deviceState(
  overview: Overview,
  live: Live | undefined,
  device: Device,
  now: number,
): DeviceState {
  if (!device.approved) return { tone: "neutral", text: m.device_blocked(), rank: 0 };
  const issues = folderIssues(overview, live, device);
  const errors = issues.filter((i) => i.kind === "error").length;
  if (errors > 0) {
    return {
      tone: "danger",
      text: byCount(errors, m.device_state_errors_one, () =>
        m.device_state_errors_other({ count: errors }),
      ),
      rank: 0,
    };
  }
  const own = issues.filter((i) => i.kind === "own").length;
  if (own > 0) {
    return {
      tone: "warn",
      text: byCount(own, m.device_state_own_one, () => m.device_state_own_other({ count: own })),
      rank: 0,
    };
  }
  // Someone has to accept it in the app, so the phone sorts first; nothing is wrong, hence info.
  if (issues.length > 0) return { tone: "info", text: m.device_state_invited(), rank: 0 };
  if (!device.online) {
    const text =
      device.lastSeen === null
        ? m.device_offline()
        : m.device_state_offline_since({ since: since(now - device.lastSeen) });
    return { tone: "neutral", text, rank: 2 };
  }
  // Only an online device can take the update now; offline, its age is the news.
  if (agentOutdated(device, overview.version)) {
    return { tone: "warn", text: m.update_available(), rank: 0 };
  }
  const percent = deviceProgress(overview, live, device.id);
  // Below 100 % with nothing to fetch, only deletions are left: in sync, as `deviceSummary` says.
  if (percent !== undefined && waitingChanges(overview, live, device.id) > 0) {
    return { tone: "info", text: m.badge_running_percent({ percent }), rank: 1 };
  }
  const standings = sharesOfDevice(overview, device.id).map((s) =>
    standing(live, s.folderId, device, overview.revision),
  );
  if (standings.includes("unknown")) return { tone: "neutral", text: unknownText(live), rank: 1 };
  if (standings.includes("setup")) return { tone: "info", text: m.badge_setup(), rank: 1 };
  return { tone: "ok", text: m.device_in_sync(), rank: 1 };
}

/** The devices in the order of their state, the Zentrale's order within the same rank. */
export function sortDevices(devices: readonly Device[], rank: (device: Device) => Rank): Device[] {
  return devices
    .map((device, index) => ({ device, index, rank: rank(device) }))
    .sort((a, b) => a.rank - b.rank || a.index - b.index)
    .map(({ device }) => device);
}

/**
 * What the system and the agent are, in small print: "Linux · Agent 0.1.8". A device without an
 * agent (one that runs only Syncthing, as on Android) has no agent version and says nothing
 * about one.
 */
export function deviceMeta(device: Pick<Device, "os" | "agentVersion" | "managed">) {
  const agent = device.agentVersion ? m.device_meta_agent({ version: device.agentVersion }) : "";
  return [deviceSystem(device), agent].filter(Boolean).join(" · ");
}

/**
 * The system in words, the one place for cards, list and device page: "Linux", "Windows"; a
 * phone without the agent "Android · Syncthing-Fork · ohne Agent".
 */
export const deviceSystem = (device: Pick<Device, "os" | "managed">) =>
  device.managed ? osLabel(device.os) : m.phone_badge();
