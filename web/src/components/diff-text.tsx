import type { DiffLine } from "../lib/diff";
import { cn } from "../lib/utils";

/** Lines of text, removed and added ones marked; for a conflict and for a version. */
export function DiffText({ lines }: { lines: DiffLine[] }) {
  return (
    <pre
      // A scrollable region must be focusable to scroll it with the keyboard (WCAG 2.1.1).
      // biome-ignore lint/a11y/noNoninteractiveTabindex: see above
      tabIndex={0}
      className="max-h-72 overflow-auto rounded-md bg-subtle p-2 font-mono text-xs leading-5"
    >
      {lines.map((line, index) => (
        <span
          // Lines can repeat; their position is their identity here.
          // biome-ignore lint/suspicious/noArrayIndexKey: see above
          key={index}
          className={cn(
            "block whitespace-pre-wrap",
            line.kind === "removed" && "bg-danger-surface text-danger",
            line.kind === "added" && "bg-ok-surface text-ok-foreground",
          )}
        >
          {line.kind === "removed" ? "- " : line.kind === "added" ? "+ " : "  "}
          {line.text}
        </span>
      ))}
    </pre>
  );
}
