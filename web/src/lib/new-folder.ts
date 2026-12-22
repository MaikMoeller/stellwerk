import type { Api, Device, Folder } from "../api/types";

type NewFolder = { label: string; device?: Device; path: string };

/**
 * The folder on the server, and with a device chosen, on that device at once ("both"). These are
 * two requests, and the server may refuse the path in the second: `onCreated` gets the folder in
 * between, and as `created` in the next try it is used again instead of creating another one.
 */
export async function saveNewFolder(
  api: Pick<Api, "createFolder" | "updateFolder" | "applyShares">,
  { label, device, path }: NewFolder,
  created: Folder | undefined,
  onCreated: (folder: Folder) => void,
): Promise<void> {
  const folder = created ?? (await api.createFolder(label));
  // The name may have changed in every try so far, so it is always sent again.
  if (created) await api.updateFolder(created.id, { label });
  else onCreated(folder);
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
