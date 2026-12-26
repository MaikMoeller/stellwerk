import type { Device, Folder } from "../api/types";
import { cellKey, type Draft, type DraftPaths } from "../lib/matrix";
import { defaultPath } from "../lib/paths";
import { m } from "../paraglide/messages.js";
import { PathField } from "./path-field";

/** For each folder the draft puts on a device for the first time: where it goes there. */
export function NewSharePaths({
  shares,
  folders,
  devices,
  paths,
  sending,
  onChange,
}: {
  shares: readonly { folderId: string; deviceId: string }[];
  folders: readonly Folder[];
  devices: readonly Device[];
  paths: DraftPaths;
  /** Cells under way to the server: their paths are fixed, a share gets its path only once here. */
  sending: Draft | undefined;
  onChange: (key: string, path: string) => void;
}) {
  return (
    <div className="flex flex-col gap-3 border-b border-border px-5 py-4">
      <div className="flex flex-col gap-0.5">
        <span className="font-medium">{m.matrix_new_paths_title()}</span>
        <span className="text-[13px] text-muted-foreground">{m.matrix_new_paths_hint()}</span>
      </div>
      {shares.map(({ folderId, deviceId }) => {
        const folder = folders.find((f) => f.id === folderId);
        const device = devices.find((d) => d.id === deviceId);
        if (!folder || !device) return null;
        const key = cellKey(folderId, deviceId);
        const label = m.share_path_label({ folder: folder.label, device: device.name });
        return (
          <div
            key={key}
            className="grid grid-cols-[minmax(0,1fr)] gap-2 sm:grid-cols-[minmax(160px,1fr)_3fr] sm:items-center"
          >
            <span className="text-sm wrap-anywhere">{label}</span>
            <PathField
              device={device}
              label={label}
              value={paths[key] ?? ""}
              placeholder={defaultPath(folder.label)}
              disabled={sending?.has(key)}
              onChange={(path) => onChange(key, path)}
            />
          </div>
        );
      })}
    </div>
  );
}
