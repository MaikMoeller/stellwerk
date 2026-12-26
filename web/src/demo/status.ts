import type { Completion, Device, Live, Share } from "../api/types";
import { type DemoState, demoLive } from "./fixtures";

/** Only the entries of folders that still exist, as the server filters them (live.rs, `view`). */
const ofFolders = <T>(byFolder: Readonly<Record<string, T>>, state: DemoState) =>
  Object.fromEntries(
    Object.entries(byFolder).filter(([id]) => state.folders.some((f) => f.id === id)),
  );

/** How the hub sees a folder shared just now: taken at once by an agent, offered to a phone. */
function freshShare(device: Device | undefined): Completion {
  const done = { percent: 100, needBytes: 0, needItems: 0 };
  if (!device?.online) return { ...done, share: "unknown" };
  return { ...done, share: device.managed ? "accepted" : "offered" };
}

const EMPTY_FOLDER = {
  state: "idle" as const,
  globalFiles: 0,
  globalBytes: 0,
  needFiles: 0,
  needBytes: 0,
  errors: 0,
};

/** The fixtures' live state for what the demo's configuration became since. */
export function demoStatus(state: DemoState, now: number): Live {
  const live = demoLive(now);
  const completionOf = ({ folderId, deviceId }: Share) =>
    live.hub.completion[folderId]?.[deviceId] ??
    freshShare(state.devices.find((d) => d.id === deviceId));
  return {
    ...live,
    hub: {
      folders: Object.fromEntries(
        state.folders.map(({ id }) => [id, live.hub.folders[id] ?? EMPTY_FOLDER]),
      ),
      completion: Object.fromEntries(
        state.folders.map(({ id }) => [
          id,
          Object.fromEntries(
            state.shares
              .filter((share) => share.folderId === id)
              .map((share) => [share.deviceId, completionOf(share)]),
          ),
        ]),
      ),
    },
    conflicts: structuredClone(ofFolders(state.conflicts, state)),
    waiting: structuredClone(state.waiting),
    pending: structuredClone(state.pending),
  };
}
