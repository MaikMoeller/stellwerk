import { Check } from "lucide-react";
import type { ReactNode } from "react";
import type { Overview } from "../api/types";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { Button } from "./ui/button";
import { Card } from "./ui/card";

/** Whether the first folder is on a device yet; until then the overview shows the way there. */
export const isSetUp = (overview: Overview) =>
  overview.devices.length > 0 && overview.shares.length > 0;

/**
 * The way from an empty server to the first synced folder, with what is done ticked off. The page
 * holds the dialogs: a step goes as soon as its device or folder is there, before its dialog is done.
 */
export function StartCard({
  overview,
  onPair,
  onNewFolder,
}: {
  overview: Overview;
  onPair: () => void;
  onNewFolder: () => void;
}) {
  const paired = overview.devices.length > 0;
  const created = overview.folders.length > 0;
  return (
    <Card aria-labelledby="start-title" className="flex flex-col gap-1 px-5 py-4">
      <h2 id="start-title" className="text-base font-semibold">
        {m.start_title()}
      </h2>
      <ol className="flex flex-col">
        <Step
          number={1}
          done={paired}
          title={m.start_pair()}
          text={m.start_pair_text()}
          action={<Button onClick={onPair}>{m.pair_device()}</Button>}
        />
        <Step
          number={2}
          done={created}
          title={m.start_folder()}
          text={m.start_folder_text()}
          action={paired && <Button onClick={onNewFolder}>{m.new_folder()}</Button>}
        />
        <Step number={3} done={false} title={m.start_share()} text={m.start_share_text()} />
      </ol>
    </Card>
  );
}

function Step({
  number,
  done,
  title,
  text,
  action,
}: {
  number: number;
  done: boolean;
  title: string;
  text: string;
  action?: ReactNode;
}) {
  return (
    <li className="flex flex-wrap items-center gap-3 border-t border-border py-3 first:border-0">
      <span
        className={cn(
          "grid size-8 shrink-0 place-items-center rounded-full text-sm font-medium",
          done ? "bg-ok-surface text-ok" : "bg-muted",
        )}
      >
        {done ? <Check className="size-4" role="img" aria-label={m.start_done()} /> : number}
      </span>
      <div className="flex min-w-48 flex-1 flex-col">
        <span className="text-sm font-medium">{title}</span>
        <span className="text-[13px] text-muted-foreground">{text}</span>
      </div>
      {!done && action}
    </li>
  );
}
