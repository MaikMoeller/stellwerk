import type { Device, Live, Overview } from "../api/types";
import { m } from "../paraglide/messages.js";
import { agentOutdated } from "./devices";
import { osLabel, since } from "./format";
import { byCount } from "./i18n";
import { deviceProgress, keepsOwn, type Tone, waitingChanges } from "./live";

// A device in one word, for its card and its line in the list: does someone have to do
// something? Pure functions, tested without React.

/** Problems first, then online, then offline: the order of the cards and the list. */
export type Rank = 0 | 1 | 2;

export type DeviceState = { tone: Tone | "danger"; text: string; rank: Rank };

/** A folder on the device that needs a look: an error, or changes of its own it keeps. */
export type FolderIssue = { folderId: string; label: string; kind: "error" | "own" };

/** "Fehler", "eigene Fassung": what is wrong, after the folder's name. */
export const issueText = (issue: FolderIssue) =>
  issue.kind === "error" ? m.badge_error() : m.device_issue_own();

/** Folders on the device with an error or changes of its own the others lack. */
export function folderIssues(
  overview: Overview,
  live: Live | undefined,
  device: Device,
): FolderIssue[] {
  if (!device.approved) return [];
  return overview.shares
    .filter((s) => s.deviceId === device.id)
    .flatMap((share): FolderIssue[] => {
      const folder = overview.folders.find((f) => f.id === share.folderId);
      if (!folder) return [];
      const status = live?.devices[device.id]?.folders[folder.id];
      // Errors count only while the device is online, as in `folderErrors`: an old report of
      // an offline device says nothing about now.
      const failed = device.online && (Boolean(status?.error) || (status?.errors ?? 0) > 0);
      if (failed) return [{ folderId: folder.id, label: folder.label, kind: "error" }];
      if (keepsOwn(live, folder.id, device.id)) {
        return [{ folderId: folder.id, label: folder.label, kind: "own" }];
      }
      return [];
    });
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
  if (issues.length > 0) {
    const count = issues.length;
    return {
      tone: "warn",
      text: byCount(count, m.device_state_own_one, () => m.device_state_own_other({ count })),
      rank: 0,
    };
  }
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
export function deviceMeta(device: Pick<Device, "os" | "agentVersion">) {
  const agent = device.agentVersion ? m.device_meta_agent({ version: device.agentVersion }) : "";
  return [deviceSystem(device), agent].filter(Boolean).join(" · ");
}

/** The system in words, the one place for cards, list and device page: "Linux", "Windows". */
export const deviceSystem = (device: Pick<Device, "os">) => osLabel(device.os);
