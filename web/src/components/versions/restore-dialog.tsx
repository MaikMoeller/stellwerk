import { type ReactNode, type RefObject, useState } from "react";
import { errorMessage } from "../../lib/errors";
import { m } from "../../paraglide/messages.js";
import { Button } from "../ui/button";
import { Dialog, DialogClose, DialogContent, DialogTrigger } from "../ui/dialog";

/** Führt `action` aus und merkt sich, ob es läuft und woran es scheiterte; `onDone` nach Erfolg. */
export function useRun(action: () => Promise<unknown>, onDone: () => void) {
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Error | null>(null);
  const run = async () => {
    setPending(true);
    setError(null);
    try {
      await action();
      onDone();
    } catch (err) {
      setError(err instanceof Error ? err : new Error(String(err)));
    } finally {
      setPending(false);
    }
  };
  return { run, pending, error };
}

export function RunError({ error }: { error: Error | null }) {
  return error ? (
    <p role="alert" className="text-sm text-danger">
      {errorMessage(error)}
    </p>
  ) : null;
}

/** Fragt vor dem Wiederherstellen nach und schließt sich erst, wenn es geklappt hat. */
export function RestoreDialog({
  trigger,
  title,
  text,
  confirm,
  onConfirm,
  returnFocus,
  children,
}: {
  trigger: ReactNode;
  title: string;
  text: string;
  confirm: string;
  onConfirm: () => Promise<unknown>;
  /** Wohin der Fokus nach dem Schließen geht, wenn der Auslöser dann nicht mehr da ist. */
  returnFocus?: RefObject<HTMLElement | null>;
  children?: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  const { run, pending, error } = useRun(onConfirm, () => setOpen(false));
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>{trigger}</DialogTrigger>
      <DialogContent
        title={title}
        description={text}
        onCloseAutoFocus={(event) => {
          const target = returnFocus?.current;
          if (!target) return;
          event.preventDefault();
          target.focus();
        }}
      >
        {children}
        <RunError error={error} />
        <div className="flex justify-end gap-2">
          <DialogClose asChild>
            <Button variant="outline">{m.cancel()}</Button>
          </DialogClose>
          <Button disabled={pending} onClick={run}>
            {confirm}
          </Button>
        </div>
      </DialogContent>
    </Dialog>
  );
}
