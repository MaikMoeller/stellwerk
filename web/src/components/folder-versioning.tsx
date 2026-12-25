import type { Folder } from "../api/types";
import { api } from "../backend";
import { byCount } from "../lib/i18n";
import { keepChoices, keepDays, keepWarning, versioningFor } from "../lib/versioning";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { DoneNote, ErrorNote } from "./ui/feedback";
import { Field } from "./ui/input";
import { Select } from "./ui/select";
import { useSavedField } from "./use-saved-field";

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
  const choice = useSavedField(current, (sent) =>
    api.updateFolder(folder.id, { versioning: versioningFor(sent) }),
  );
  const { value: days, save } = choice;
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
              value={String(days)}
              onValueChange={(next) => choice.set(Number(next))}
              options={keepChoices(current).map((option) => ({
                value: String(option),
                label: keepLabel(option),
              }))}
            />
            <Button
              variant="outline"
              disabled={days === current || save.isPending}
              onClick={() => confirmed() && save.mutate(days)}
            >
              {m.settings_versions_save()}
            </Button>
          </div>
        )}
      </Field>
      <p className="text-[13px] text-muted-foreground">{m.settings_versions_hint()}</p>
      <ErrorNote error={save.error} />
      <DoneNote text={save.isSuccess && !choice.edited ? m.saved() : undefined} />
    </Card>
  );
}
