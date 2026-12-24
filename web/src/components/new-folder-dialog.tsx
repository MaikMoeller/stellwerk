import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Plus } from "lucide-react";
import { type FormEvent, useState } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { overviewQuery, refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { MAX_LABEL, sameLabel } from "../lib/folder-list";
import type { TemplateId } from "../lib/ignore-templates";
import { matrixDevices } from "../lib/matrix";
import { saveNewFolder } from "../lib/new-folder";
import { baseName, defaultPath } from "../lib/paths";
import { m } from "../paraglide/messages.js";
import { patternsOf, TemplateChoices } from "./ignore-templates";
import { PathField } from "./path-field";
import { Button } from "./ui/button";
import { Dialog, DialogContent, type DialogState, DialogTrigger } from "./ui/dialog";
import { Field, Input } from "./ui/input";
import { Select } from "./ui/select";

export function NewFolderDialog({ state }: { state?: DialogState }) {
  const own = useState(false);
  const [open, setOpen] = state ?? own;
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button>
          <Plus aria-hidden="true" />
          {m.new_folder()}
        </Button>
      </DialogTrigger>
      {open && <NewFolderForm onDone={() => setOpen(false)} />}
    </Dialog>
  );
}

function NewFolderForm({ onDone }: { onDone: () => void }) {
  const overview = useQuery(overviewQuery).data;
  const devices = overview ? matrixDevices(overview) : [];
  const [label, setLabel] = useState("");
  // The first online device: the folder usually starts where its files are.
  const [deviceId, setDeviceId] = useState(() => devices.find((d) => d.online)?.id ?? "");
  const [path, setPath] = useState("");
  const [templates, setTemplates] = useState<TemplateId[]>([]);
  const ignorePatterns = patternsOf(templates);
  const device = devices.find((d) => d.id === deviceId);
  // The server has the folder, but refused its path: the next try goes on with it.
  const [created, setCreated] = useState<Folder>();
  const taken = overview?.folders.some((f) => f.id !== created?.id && sameLabel(f.label, label));
  const queryClient = useQueryClient();
  const create = useMutation({
    mutationFn: () =>
      saveNewFolder(api, { label, device, path, ignorePatterns }, created, setCreated),
    onError: () => refresh(queryClient),
    onSuccess: async () => {
      await refresh(queryClient);
      onDone();
    },
  });

  const pick = (picked: string) => {
    if (!label.trim() || label === baseName(path)) setLabel(baseName(picked));
    setPath(picked);
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (label.trim() && !taken) create.mutate();
  };

  return (
    <DialogContent title={m.new_folder()} description={m.new_folder_description()}>
      <form onSubmit={submit} className="flex flex-col gap-4">
        {devices.length > 0 && (
          <Field label={m.new_folder_device()}>
            {(id) => (
              <Select
                id={id}
                value={deviceId}
                onValueChange={setDeviceId}
                options={[
                  ...devices.map((d) => ({ value: d.id, label: d.name })),
                  { value: "", label: m.new_folder_server_only() },
                ]}
              />
            )}
          </Field>
        )}
        {device && (
          <Field label={m.new_folder_path({ device: device.name })}>
            {(id) => (
              <PathField
                id={id}
                device={device}
                value={path}
                onChange={setPath}
                onPick={pick}
                placeholder={defaultPath(label)}
              />
            )}
          </Field>
        )}
        <Field label={m.name()}>
          {(id) => (
            <Input
              id={id}
              maxLength={MAX_LABEL}
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder={m.new_folder_placeholder()}
            />
          )}
        </Field>
        {taken && <p className="text-sm text-danger">{m.folder_name_taken()}</p>}
        <TemplateChoices picked={templates} onChange={setTemplates} />
        {create.error && <p className="text-sm text-danger">{errorMessage(create.error)}</p>}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="outline" onClick={onDone}>
            {m.cancel()}
          </Button>
          <Button type="submit" disabled={!label.trim() || taken || create.isPending}>
            {m.create()}
          </Button>
        </div>
      </form>
    </DialogContent>
  );
}
