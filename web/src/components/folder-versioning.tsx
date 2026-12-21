import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import type { Folder } from "../api/types";
import { api } from "../backend";
import { refresh } from "../backend/queries";
import { errorMessage } from "../lib/errors";
import { byCount } from "../lib/i18n";
import { keepChoices, keepDays, keepWarning, versioningFor } from "../lib/versioning";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Field, Select } from "./ui/input";

/** „Aus“, „30 Tage“, „1 Jahr“: volle Jahre in Jahren, alles andere in Tagen. */
export function keepLabel(days: number): string {
  if (days === 0) return m.settings_versions_off();
  if (days % 365 === 0) {
    const count = days / 365;
    return byCount(
      count,
      () => m.settings_versions_years_one({ count }),
      () => m.settings_versions_years_other({ count }),
    );
  }
  return byCount(
    days,
    () => m.settings_versions_days_one({ count: days }),
    () => m.settings_versions_days_other({ count: days }),
  );
}

/** Wie lange der Server Versionen des Ordners hält; vor Aus oder kürzer eine Rückfrage. */
export function FolderVersioning({ folder }: { folder: Folder }) {
  const current = keepDays(folder.versioning);
  const [days, setDays] = useState(current);
  const queryClient = useQueryClient();
  const save = useMutation({
    mutationFn: () => api.updateFolder(folder.id, { versioning: versioningFor(days) }),
    onSuccess: () => refresh(queryClient),
  });
  const confirmed = () => {
    const warning = keepWarning(current, days);
    if (warning === "off") {
      return window.confirm(m.settings_versions_confirm_off({ folder: folder.label }));
    }
    if (warning === "shorter") {
      return window.confirm(
        m.settings_versions_confirm_shorter({ folder: folder.label, keep: keepLabel(days) }),
      );
    }
    return true;
  };

  return (
    <Card className="flex flex-col gap-3 p-5">
      <h2 className="text-base font-semibold">{m.settings_versions_title()}</h2>
      <Field label={m.settings_versions_label()}>
        {(id) => (
          <div className="flex flex-wrap gap-2">
            <Select
              id={id}
              className="max-w-48"
              value={days}
              onChange={(e) => setDays(Number(e.target.value))}
            >
              {keepChoices(current).map((choice) => (
                <option key={choice} value={choice}>
                  {keepLabel(choice)}
                </option>
              ))}
            </Select>
            <Button
              variant="outline"
              disabled={days === current || save.isPending}
              onClick={() => confirmed() && save.mutate()}
            >
              {m.settings_versions_save()}
            </Button>
          </div>
        )}
      </Field>
      <p className="text-[13px] text-muted-foreground">{m.settings_versions_hint()}</p>
      {save.error && <p className="text-sm text-danger">{errorMessage(save.error)}</p>}
    </Card>
  );
}
