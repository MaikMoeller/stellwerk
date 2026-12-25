import type { Device, Folder, Share } from "../api/types";
import { demoDirectory } from "./folders";

// Which paths a device takes: from the home directory or a root, and no two folders in one
// directory, as the server checks it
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

/** Whether the path says by itself where it is. */
const fromARoot = (path: string, os: string): boolean =>
  os === "windows"
    ? /^(~$|~[\\/]|[a-z]:[\\/]|[\\/]{2}.)/i.test(path)
    : path === "~" || path.startsWith("~/") || path.startsWith("/");

/** The server's words for the first new or moved share whose path the device does not take. */
export function refusal(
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
      if (!fromARoot(share.path, device.os)) {
        const example = device.os === "windows" ? "D:\\" : "/";
        return [
          `${label(share)} (${share.path}) on ${device.name}: a path starts with ~/ for the home directory or with ${example}`,
        ];
      }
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
