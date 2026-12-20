import { useQuery } from "@tanstack/react-query";
import { api } from "../backend";
import { prefixesToIgnore, withProtonTemplate } from "../lib/proton";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";

/**
 * Schlägt die Vorlage „Spiel (Proton)“ vor, sobald der Hub im Ordner einen Prefix findet, den
 * die Muster noch nicht ignorieren. Übernehmen ändert nur das Textfeld; gespeichert wird wie
 * sonst mit „Muster speichern“.
 */
export function ProtonTemplate({
  folderId,
  lines,
  onApply,
}: {
  folderId: string;
  lines: string[];
  onApply: (lines: string[]) => void;
}) {
  const { data: prefixes = [] } = useQuery({
    queryKey: ["proton-prefixes", folderId],
    queryFn: () => api.protonPrefixes(folderId),
  });
  const missing = prefixesToIgnore(lines, prefixes);
  if (missing.length === 0) return null;

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 rounded-md border border-border bg-muted/40 px-3 py-2.5">
      <div className="flex min-w-0 flex-col gap-0.5">
        <span className="text-sm font-medium">{m.proton_template_title()}</span>
        <span className="text-[13px] text-muted-foreground">
          {m.proton_template_hint({ prefixes: missing.map((p) => `${p}/`).join(", ") })}
        </span>
      </div>
      <Button variant="outline" onClick={() => onApply(withProtonTemplate(lines, missing))}>
        {m.proton_template_apply()}
      </Button>
    </div>
  );
}
