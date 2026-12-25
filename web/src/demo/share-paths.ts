import type { Device, Folder, Share } from "../api/types";
import { demoDirectory } from "./folders";

// No two folders in one directory on a device, as the server checks it
// (crates/zentrale/src/share_paths.rs), with the paths of the demo's devices.

/** The components of a path with `~` written out; Windows and macOS ignore case. */
function parts(path: string, os: string): string[] {
  const absolute = path.replace(/^~(?=[\\/]|$)/, () => demoDirectory(os, "").path);
  const folded = os === "linux" ? absolute : absolute.toLowerCase();
  return (os === "windows" ? folded.replaceAll("\\", "/") : folded)
    .split("/")
    .filter((name) => name !== "" && name !== ".");
}

/** Whether two paths are the same directory or one lies inside the other. */
function overlap(a: string, b: string, os: string): boolean {
  const [one, other] = [parts(a, os), parts(b, os)];
  return one.slice(0, other.length).every((name, i) => name === other[i]);
}

/** The server's words for the first new or moved share that overlaps another folder. */
export function collision(
  devices: readonly Device[],
  folders: readonly Folder[],
  before: readonly Share[],
  after: readonly Share[],
): string | undefined {
  const label = (share: Share) => folders.find((f) => f.id === share.folderId)?.label;
  const same = (a: Share, b: Share) =>
    a.folderId === b.folderId && a.deviceId === b.deviceId && a.path === b.path;
  return after
    .filter((share) => !before.some((old) => same(old, share)))
    .flatMap((share) => {
      const device = devices.find((d) => d.id === share.deviceId && d.managed);
      if (!device) return [];
      const other = after.find(
        (o) =>
          o.deviceId === share.deviceId &&
          o.folderId !== share.folderId &&
          overlap(share.path, o.path, device.os),
      );
      return other
        ? [
            `${label(share)} (${share.path}) and ${label(other)} (${other.path}) would share a directory on ${device.name}: choose a separate path`,
          ]
        : [];
    })[0];
}
