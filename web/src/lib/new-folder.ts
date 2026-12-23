import type { Api, Device, Folder } from "../api/types";

type NewFolder = { label: string; device?: Device; path: string; ignorePatterns: string[] };

/**
 * A new folder with this name, or the one `created` in an earlier try whose next step failed;
 * `onCreated` gets a new one to remember.
 */
export async function namedFolder(
  api: Pick<Api, "createFolder" | "updateFolder">,
  label: string,
  created: Folder | undefined,
  onCreated: (folder: Folder) => void,
): Promise<Folder> {
  if (!created) {
    const folder = await api.createFolder(label);
    onCreated(folder);
    return folder;
  }
  // The name may have changed in every try so far, so it is always sent again.
  await api.updateFolder(created.id, { label });
  return { ...created, label: label.trim() };
}

/**
 * The folder on the server, and with a device chosen, on that device at once ("both"). These are
 * several requests, and the server may refuse the path in the last: `onCreated` gets the folder in
 * between, and as `created` in the next try it is used again instead of creating another one.
 * The patterns come before the device, so the hub never asks it for what they ignore.
 */
export async function saveNewFolder(
  api: Pick<Api, "createFolder" | "updateFolder" | "applyShares">,
  { label, device, path, ignorePatterns }: NewFolder,
  created: Folder | undefined,
  onCreated: (folder: Folder) => void,
): Promise<void> {
  const folder = await namedFolder(api, label, created, onCreated);
  // An earlier try may have set patterns that are no longer wanted, so a next one sends none too.
  if (created || ignorePatterns.length > 0) await api.updateFolder(folder.id, { ignorePatterns });
  if (!device) return;
  await api.applyShares([
    {
      folderId: folder.id,
      deviceId: device.id,
      mode: "sendReceive",
      path: path.trim() || undefined,
    },
  ]);
}
