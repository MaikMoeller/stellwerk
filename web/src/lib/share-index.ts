import type { Device, Folder, Overview, Share } from "../api/types";
import { once } from "./once";

// The shares of an overview by folder, by device and by both. The matrix asks for every cell, and
// looking through all shares each time takes seconds with 200 folders on 50 devices.

type ShareIndex = {
  byCell: ReadonlyMap<string, Share>;
  byFolder: ReadonlyMap<string, readonly Share[]>;
  byDevice: ReadonlyMap<string, readonly Share[]>;
};

export const cellKey = (folderId: string, deviceId: string) => `${folderId}\u0000${deviceId}`;

function group<T>(items: readonly T[], key: (item: T) => string): Map<string, T[]> {
  const groups = new Map<string, T[]>();
  for (const item of items) {
    const found = groups.get(key(item));
    if (found) found.push(item);
    else groups.set(key(item), [item]);
  }
  return groups;
}

const indexOf = once(
  (shares: readonly Share[]): ShareIndex => ({
    byCell: new Map(shares.map((s) => [cellKey(s.folderId, s.deviceId), s])),
    byFolder: group(shares, (s) => s.folderId),
    byDevice: group(shares, (s) => s.deviceId),
  }),
);

const byId = once(
  (items: readonly { id: string }[]): ReadonlyMap<string, { id: string }> =>
    new Map(items.map((item) => [item.id, item])),
);

const NONE: readonly Share[] = [];

export const shareOf = (overview: Pick<Overview, "shares">, folderId: string, deviceId: string) =>
  indexOf(overview.shares).byCell.get(cellKey(folderId, deviceId));

export const sharesOfFolder = (overview: Pick<Overview, "shares">, folderId: string) =>
  indexOf(overview.shares).byFolder.get(folderId) ?? NONE;

export const sharesOfDevice = (overview: Pick<Overview, "shares">, deviceId: string) =>
  indexOf(overview.shares).byDevice.get(deviceId) ?? NONE;

export const folderById = (overview: Pick<Overview, "folders">, id: string) =>
  byId(overview.folders).get(id) as Folder | undefined;

export const deviceById = (devices: readonly Device[], id: string) =>
  byId(devices).get(id) as Device | undefined;
