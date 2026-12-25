import type { Live, Overview, ShareChange } from "../api/types";
import { m } from "../paraglide/messages.js";
import { formatBytes } from "./live";
import { modeLabel, storedMode } from "./matrix";

/** What a draft will do, one sentence per change, before anyone clicks „Apply“. */
export function draftSummary(
  overview: Overview,
  live: Live | undefined,
  changes: readonly ShareChange[],
): { key: string; text: string }[] {
  return changes.map((change) => ({
    key: `${change.folderId} ${change.deviceId}`,
    text: changeText(overview, live, change),
  }));
}

function changeText(
  overview: Overview,
  live: Live | undefined,
  { folderId, deviceId, mode }: ShareChange,
): string {
  const folder = overview.folders.find((f) => f.id === folderId)?.label ?? folderId;
  const device = overview.devices.find((d) => d.id === deviceId)?.name ?? deviceId;
  const before = storedMode(overview, folderId, deviceId);
  if (!mode) return m.draft_off({ folder, device });
  if (before !== "off") {
    return m.draft_mode({ folder, device, from: modeLabel(before), to: modeLabel(mode) });
  }
  // What only sends brings its own files; the others need room for the server's copy.
  const bytes = mode === "sendOnly" ? 0 : (live?.hub.folders[folderId]?.globalBytes ?? 0);
  return bytes > 0
    ? m.draft_new_size({ folder, device, size: formatBytes(bytes) })
    : m.draft_new({ folder, device });
}
