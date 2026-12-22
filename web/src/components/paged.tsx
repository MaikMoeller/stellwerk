import { useState } from "react";
import { formatCount } from "../lib/live";
import { m } from "../paraglide/messages.js";

/** Zeigt von langen Listen erst `size` Einträge und mit jedem Klick auf [`More`] weitere. */
export function usePaged(size: number, ...lists: readonly (readonly unknown[])[]) {
  const [shown, setShown] = useState(size);
  const next = lists
    .map((list) => Math.min(Math.max(list.length - shown, 0), size))
    .reduce((sum, count) => sum + count, 0);
  return { shown, next, more: () => setShown(shown + size) };
}

/** „Weitere 100 anzeigen“; nichts, wenn schon alles da ist. */
export function More({ next, more }: { next: number; more: () => void }) {
  if (next === 0) return null;
  return (
    <button
      type="button"
      onClick={more}
      className="min-h-9 cursor-pointer self-start text-xs font-medium underline underline-offset-2 pointer-coarse:min-h-11"
    >
      {m.files_more({ count: formatCount(next) })}
    </button>
  );
}
