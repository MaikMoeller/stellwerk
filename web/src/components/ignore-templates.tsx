import { useQuery } from "@tanstack/react-query";
import { api } from "../backend";
import {
  hasTemplate,
  TEMPLATE_IDS,
  TEMPLATE_PATTERNS,
  type TemplateId,
  withTemplate,
} from "../lib/ignore-templates";
import { missingPatterns, prefixesToIgnore, withPatterns } from "../lib/proton";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";

const TEXT: Record<TemplateId, { title: () => string; hint: () => string }> = {
  game: { title: m.template_game, hint: m.template_game_hint },
  system: { title: m.template_system, hint: m.template_system_hint },
  development: { title: m.template_development, hint: m.template_development_hint },
  temporary: { title: m.template_temporary, hint: m.template_temporary_hint },
};

type Lines = { lines: string[]; onApply: (lines: string[]) => void };

/**
 * Die Vorlagen über dem Textfeld, immer zur Wahl. Übernehmen ändert nur das Textfeld; gespeichert
 * wird wie sonst mit „Muster speichern“.
 */
export function IgnoreTemplates({ folderId, lines, onApply }: Lines & { folderId: string }) {
  return (
    <section aria-label={m.templates()} className="flex flex-col gap-1.5">
      <h3 className="text-sm font-medium">{m.templates()}</h3>
      <ul className="divide-y divide-border rounded-md border border-border bg-muted/40 px-3">
        <GameRow folderId={folderId} lines={lines} onApply={onApply} />
        {TEMPLATE_IDS.filter((id) => id !== "game").map((id) => (
          <TemplateRow
            key={id}
            id={id}
            hint={TEXT[id].hint()}
            applied={hasTemplate(lines, id)}
            onApply={() => onApply(withTemplate(lines, id))}
          />
        ))}
      </ul>
    </section>
  );
}

const gameHint = (lines: string[], found: string[], applied: boolean) => {
  if (found.length > 0) {
    return m.proton_template_hint({ prefixes: found.map((p) => `${p}/`).join(", ") });
  }
  // Mit einzelnen Prefixen in den Mustern sind nicht alle ignoriert, die noch kommen.
  return applied && !hasTemplate(lines, "game")
    ? m.template_game_single_hint()
    : m.template_game_hint();
};

/** Für die Prefixe, die der Hub im Ordner findet, sonst für die üblichen Namen. */
function GameRow({ folderId, lines, onApply }: Lines & { folderId: string }) {
  const {
    data: prefixes = [],
    isPending,
    failureCount,
  } = useQuery({
    queryKey: ["proton-prefixes", folderId],
    queryFn: () => api.protonPrefixes(folderId),
  });
  // Erst die Antwort des Hubs sagt, welche Muster die Vorlage hat; ohne sie gelten die üblichen.
  if (isPending && failureCount === 0) return null;
  const missing = missingPatterns(lines, prefixes);
  const found = prefixesToIgnore(lines, prefixes);
  return (
    <TemplateRow
      id="game"
      hint={gameHint(lines, found, missing.length === 0)}
      applied={missing.length === 0}
      onApply={() => onApply(withPatterns(lines, missing))}
    />
  );
}

function TemplateRow({
  id,
  hint,
  applied,
  onApply,
}: {
  id: TemplateId;
  hint: string;
  applied: boolean;
  onApply: () => void;
}) {
  const title = TEXT[id].title();
  return (
    <li
      aria-label={title}
      className="flex flex-wrap items-center justify-between gap-x-3 gap-y-2 py-2.5"
    >
      <div className="flex min-w-0 flex-1 basis-60 flex-col gap-0.5">
        <span className="text-sm font-medium">{title}</span>
        <span className="text-[13px] break-words text-muted-foreground">{hint}</span>
      </div>
      {applied ? (
        <span className="text-[13px] text-muted-foreground">{m.template_applied()}</span>
      ) : (
        <Button
          variant="outline"
          size="sm"
          aria-label={m.template_apply_label({ template: title })}
          onClick={onApply}
        >
          {m.template_apply()}
        </Button>
      )}
    </li>
  );
}

/** Die Vorlagen zum Ankreuzen, für einen neuen Ordner. */
export function TemplateChoices({
  picked,
  onChange,
}: {
  picked: readonly TemplateId[];
  onChange: (picked: TemplateId[]) => void;
}) {
  const toggle = (id: TemplateId) =>
    onChange(picked.includes(id) ? picked.filter((p) => p !== id) : [...picked, id]);
  return (
    <fieldset className="flex flex-col">
      <legend className="text-sm font-medium">{m.new_folder_templates()}</legend>
      {TEMPLATE_IDS.map((id) => (
        <label key={id} className="flex cursor-pointer items-start gap-3 py-1.5">
          <input
            type="checkbox"
            className="mt-0.5 size-4 shrink-0 accent-primary"
            checked={picked.includes(id)}
            onChange={() => toggle(id)}
            aria-describedby={picked.includes(id) ? `template-${id}` : undefined}
          />
          <span className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm">{TEXT[id].title()}</span>
            {picked.includes(id) && (
              <span id={`template-${id}`} className="text-[13px] text-muted-foreground">
                {TEXT[id].hint()}
              </span>
            )}
          </span>
        </label>
      ))}
    </fieldset>
  );
}

/** Die Muster der angekreuzten Vorlagen. */
export const patternsOf = (picked: readonly TemplateId[]): string[] =>
  picked.flatMap((id) => [...TEMPLATE_PATTERNS[id]]);
