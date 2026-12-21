import { ArrowDown, Copy, EqualNot, TriangleAlert, X } from "lucide-react";
import { formatCount } from "../../lib/live";
import type { Sign, SignCount } from "../../lib/sync-files";
import { cn } from "../../lib/utils";
import { countLabel, signLabel } from "../../lib/why";
import { m } from "../../paraglide/messages.js";

const LOOK = {
  different: { Icon: EqualNot, tone: "bg-warn text-warn-foreground" },
  conflict: { Icon: Copy, tone: "bg-warn text-warn-foreground" },
  coming: { Icon: ArrowDown, tone: "bg-info text-info-foreground" },
  gone: { Icon: X, tone: "bg-danger-surface text-danger" },
  failed: { Icon: TriangleAlert, tone: "bg-danger-surface text-danger" },
} as const;

/** Das farbige Zeichen, für Vorleser ohne Text: Der steht daneben. */
function SignIcon({ sign, count }: { sign: Sign; count?: number }) {
  const { Icon, tone } = LOOK[sign];
  return (
    <span
      className={cn(
        "inline-flex h-6 min-w-6 items-center justify-center gap-1 rounded-md px-1.5 text-xs font-semibold tabular-nums",
        tone,
      )}
    >
      <Icon className="size-3.5 shrink-0" strokeWidth={2.4} aria-hidden="true" />
      {count !== undefined && formatCount(count)}
    </span>
  );
}

/** Eine Zelle im Baum: leer, wenn auf dieser Seite nichts zu melden ist. */
export function SignCell({ sign, count }: { sign: Sign | undefined; count?: number }) {
  return (
    <td className="px-1 py-1 text-center" title={sign && signLabel(sign)}>
      {sign && <SignIcon sign={sign} count={count} />}
      <span className="sr-only">{sign ? ` ${cellLabel(sign, count)}` : m.files_sign_none()}</span>
    </td>
  );
}

/** Nach der Zahl „kommen noch“, ohne Zahl „kommt noch“. */
const cellLabel = (sign: Sign, count: number | undefined) =>
  count === undefined ? signLabel(sign) : countLabel(sign, count);

/** Wie viele Dateien je Zeichen, nur die vorkommenden. */
export function Summary({ counts }: { counts: readonly SignCount[] }) {
  return (
    <ul aria-label={m.files_summary()} className="flex flex-wrap gap-2">
      {counts.map(({ sign, count }) => (
        <li
          key={sign}
          className="inline-flex items-center gap-2 rounded-full border border-border bg-card py-1 pr-3 pl-1 text-[13px]"
        >
          <SignIcon sign={sign} />
          <span>
            <b className="font-semibold tabular-nums">{formatCount(count)}</b>{" "}
            {countLabel(sign, count)}
          </span>
        </li>
      ))}
    </ul>
  );
}

const LEGEND: Sign[] = ["different", "coming", "gone", "failed", "conflict"];

export function Legend() {
  return (
    <ul
      aria-label={m.files_legend()}
      className="flex flex-wrap gap-x-4 gap-y-1.5 text-xs text-muted-foreground"
    >
      {LEGEND.map((sign) => (
        <li key={sign} className="inline-flex items-center gap-1.5">
          <SignIcon sign={sign} />
          {signLabel(sign)}
        </li>
      ))}
    </ul>
  );
}
