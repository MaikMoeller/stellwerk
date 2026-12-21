import type { Live, Overview } from "../api/types";
import { m } from "../paraglide/messages.js";
import { since } from "./format";
import { byCount } from "./i18n";
import { formatBytes } from "./live";
import { isWaiting } from "./matrix";

/**
 * „3 von 4 Geräten online · office-pc seit 3 Tagen offline · 4 Ordner · 18,4 GB auf dem Server ·
 * 1,2 TB frei · Revision 12“:
 * the overview's state in one line, as parts the page puts dots between.
 */
export function statusParts(overview: Overview, live: Live | undefined, now: number): string[] {
  const devices = overview.devices.filter((d) => d.approved);
  const online = devices.filter((d) => d.online).length;
  const longestOffline = devices
    .filter((d) => !d.online && d.lastSeen !== null)
    .sort((a, b) => (a.lastSeen ?? 0) - (b.lastSeen ?? 0))[0];
  const bytes = Object.values(live?.hub.folders ?? {}).reduce((sum, f) => sum + f.globalBytes, 0);
  const waiting = devices.filter((d) => isWaiting(d, overview.revision)).length;
  const folders = overview.folders.length;
  return [
    m.status_devices({ online, total: devices.length }),
    longestOffline &&
      m.stat_offline_since({
        device: longestOffline.name,
        since: since(now - (longestOffline.lastSeen ?? now)),
      }),
    byCount(folders, m.status_folders_one, () => m.status_folders_other({ count: folders })),
    live && m.status_size({ size: formatBytes(bytes) }),
    overview.hub.freeBytes !== null && m.status_free({ size: formatBytes(overview.hub.freeBytes) }),
    m.stat_revision({ revision: overview.revision }),
    waiting > 0 &&
      byCount(waiting, m.stat_waiting_one, () => m.stat_waiting_other({ count: waiting })),
  ].filter((part) => typeof part === "string");
}
