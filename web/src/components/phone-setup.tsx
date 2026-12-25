import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Camera, CircleCheck } from "lucide-react";
import { useState } from "react";
import type { Device, Folder, Mode, ShareChange } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { freeLabel } from "../lib/folder-list";
import { byCount } from "../lib/i18n";
import { namedFolder } from "../lib/new-folder";
import { appFolderType } from "../lib/phones";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Field, Input } from "./ui/input";

/** A folder the phone gets, with what to set in the app when accepting its invitation. */
type Invited = { label: string; mode: Mode };

/**
 * A phone was accepted: name it, back up its camera (a new folder the phone only sends, the
 * hub keeps versions) and pick existing folders. Then it says what to do in the app.
 */
export function PhoneSetup({ device, onDone }: { device: Device; onDone: () => void }) {
  const [invited, setInvited] = useState<Invited[] | undefined>();
  return invited ? (
    <PhoneNextSteps invited={invited} onDone={onDone} />
  ) : (
    <PhoneFolders device={device} onSaved={setInvited} onDone={onDone} />
  );
}

function PhoneFolders({
  device,
  onSaved,
  onDone,
}: {
  device: Device;
  onSaved: (invited: Invited[]) => void;
  onDone: () => void;
}) {
  const { data: overview } = useQuery(overviewQuery);
  const queryClient = useQueryClient();
  const [name, setName] = useState(device.name);
  const [camera, setCamera] = useState(true);
  // Created in a try whose sharing then failed: the next one goes on with it.
  const [created, setCreated] = useState<Folder>();
  const [picked, setPicked] = useState<ReadonlySet<string>>(new Set());
  const label = name.trim() || device.name;
  // A phone removed and added again has its old camera folder still there.
  const cameraLabel = freeLabel(
    (overview?.folders ?? []).filter((f) => f.id !== created?.id),
    m.phone_camera_folder({ device: label }),
  );
  const count = picked.size + (camera ? 1 : 0);

  const save = useMutation({
    mutationFn: async (): Promise<Invited[]> => {
      if (label !== device.name) await api.updateDevice(device.id, { name: label });
      const cameraFolder = camera
        ? await namedFolder(api, cameraLabel, created, setCreated)
        : undefined;
      const share = (folderId: string, mode: Mode): ShareChange => ({
        folderId,
        deviceId: device.id,
        mode,
      });
      const changes = [
        ...(cameraFolder ? [share(cameraFolder.id, "sendOnly")] : []),
        ...[...picked].map((folderId) => share(folderId, "sendReceive")),
      ];
      if (changes.length > 0) await api.applyShares(changes);
      const folders = overview?.folders ?? [];
      return [
        ...(cameraFolder ? [{ label: cameraFolder.label, mode: "sendOnly" as const }] : []),
        ...folders
          .filter((f) => picked.has(f.id))
          .map((f) => ({ label: f.label, mode: "sendReceive" as const })),
      ];
    },
    onSuccess: async (invited) => {
      await refresh(queryClient);
      if (invited.length === 0) onDone();
      else onSaved(invited);
    },
  });

  const toggle = (folderId: string) => {
    const next = new Set(picked);
    if (!next.delete(folderId)) next.add(folderId);
    setPicked(next);
  };
  const box =
    "flex min-h-11 cursor-pointer items-center gap-3 rounded-md border border-border px-3";

  return (
    <>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-3 rounded-lg border border-ok-border bg-ok-surface p-3 text-ok-foreground">
          <CircleCheck className="size-5 shrink-0" aria-hidden="true" />
          <div className="flex flex-col">
            <span className="font-medium">{m.phone_added()}</span>
            <span className="text-[13px]">
              {m.phone_badge()} · <span className="font-mono">{device.fingerprint}</span>
            </span>
          </div>
        </div>
        <Field label={m.name()}>
          {(id) => <Input id={id} value={name} onChange={(e) => setName(e.target.value)} />}
        </Field>
        <fieldset className="flex flex-col gap-2">
          <legend className="mb-1 text-sm font-medium">{m.pair_which_folders()}</legend>
          <label className={`${box} py-2`}>
            <input
              type="checkbox"
              className="size-4 accent-primary"
              checked={camera}
              onChange={() => setCamera(!camera)}
            />
            <Camera className="size-4 shrink-0" aria-hidden="true" />
            <span className="flex flex-1 flex-col">
              <span>{m.phone_camera()}</span>
              <span className="text-xs text-muted-foreground">
                {m.phone_camera_hint({ folder: cameraLabel })}
              </span>
            </span>
          </label>
          {overview?.folders.map((folder) => (
            <label key={folder.id} className={box}>
              <input
                type="checkbox"
                className="size-4 accent-primary"
                checked={picked.has(folder.id)}
                onChange={() => toggle(folder.id)}
              />
              <span className="flex-1">{folder.label}</span>
            </label>
          ))}
          <span className="text-xs text-muted-foreground">{m.phone_default_mode()}</span>
        </fieldset>
        {save.error && <p className="text-sm text-danger">{errorMessage(save.error)}</p>}
      </div>
      <div className="flex justify-end gap-2">
        <Button variant="outline" onClick={onDone}>
          {m.pair_later()}
        </Button>
        <Button onClick={() => save.mutate()} disabled={save.isPending}>
          {count === 0
            ? m.pair_done()
            : byCount(count, m.phone_setup_one, () => m.phone_setup_other({ count }))}
        </Button>
      </div>
    </>
  );
}

/** What is left to do on the phone: accept each invitation with the right folder type. */
function PhoneNextSteps({ invited, onDone }: { invited: Invited[]; onDone: () => void }) {
  return (
    <>
      <div className="flex flex-col gap-3">
        <h3 className="font-medium">{m.phone_next_title()}</h3>
        <p className="text-[13px]">{m.phone_next_steps()}</p>
        <ul className="flex flex-col gap-1 text-[13px]">
          {invited.map((folder) => (
            <li key={folder.label} className="rounded-md border border-border px-3 py-2">
              <span className="font-medium">{folder.label}</span>
              {" · "}
              {appFolderType(folder.mode)}
            </li>
          ))}
        </ul>
        <p className="text-xs text-muted-foreground">{m.phone_conditions()}</p>
      </div>
      <div className="flex justify-end">
        <Button onClick={onDone}>{m.pair_done()}</Button>
      </div>
    </>
  );
}
