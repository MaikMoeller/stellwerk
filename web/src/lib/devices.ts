import type { Device, Live } from "../api/types";
import { osLabel } from "./format";

export type DeviceFilter = "all" | "online" | "offline";

/** The devices list after the online filter and the search, which matches name or system. */
export function filterDevices(
  devices: readonly Device[],
  filter: DeviceFilter,
  search: string,
): Device[] {
  const needle = search.trim().toLowerCase();
  return devices.filter(
    (d) =>
      (filter === "all" || d.online === (filter === "online")) &&
      `${d.name} ${osLabel(d.os)}`.toLowerCase().includes(needle),
  );
}

/** `x.y.z` as numbers; `undefined` for anything else, such as an agent that never connected. */
function versionParts(version: string): number[] | undefined {
  const parts = version.replace(/^v/, "").split(".");
  if (parts.length !== 3 || !parts.every((p) => /^\d+$/.test(p))) return undefined;
  return parts.map(Number);
}

/** Whether a device's agent is older than the Zentrale; versions that are not `x.y.z` never are. */
export function agentOutdated(device: Device, zentrale: string): boolean {
  const agent = versionParts(device.agentVersion);
  const wanted = versionParts(zentrale);
  if (!agent || !wanted) return false;
  const index = agent.findIndex((part, i) => part !== wanted[i]);
  return index >= 0 && (agent[index] ?? 0) < (wanted[index] ?? 0);
}

/** The first agent release that updates itself on Windows. */
const WINDOWS_SELF_UPDATE = "0.1.17";

/**
 * Whether the device's agent takes an update from the Zentrale. Without a report, as for an
 * offline device after the Zentrale restarted, only a Windows agent before
 * {@link WINDOWS_SELF_UPDATE} is sure not to.
 */
export function canSelfUpdate(device: Device, live: Live | undefined): boolean {
  const oldOnWindows =
    device.os === "windows" &&
    (versionParts(device.agentVersion) === undefined || agentOutdated(device, WINDOWS_SELF_UPDATE));
  return live?.devices[device.id]?.canUpdate ?? (!device.online && !oldOnWindows);
}

/** The devices a click on „Alle aktualisieren“ updates now: approved, online, older, able to. */
export function selfUpdatable(
  devices: readonly Device[],
  live: Live | undefined,
  zentrale: string,
): Device[] {
  return devices.filter(
    (d) =>
      d.approved &&
      d.online &&
      agentOutdated(d, zentrale) &&
      live?.devices[d.id]?.canUpdate === true,
  );
}
