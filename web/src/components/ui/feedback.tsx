import { errorMessage } from "../../lib/errors";
import { cn } from "../../lib/utils";

/** Why something failed, read out at once. */
export function ErrorNote({
  error,
  className,
}: {
  error: Error | null | undefined;
  className?: string;
}) {
  if (!error) return null;
  return (
    <p role="alert" className={cn("text-sm text-danger", className)}>
      {errorMessage(error)}
    </p>
  );
}

/**
 * What was done, read out when it appears: for that the place of the message is there before it,
 * empty and without room of its own.
 */
export function DoneNote({ text, className }: { text: string | undefined; className?: string }) {
  return (
    <p role="status" className={cn("text-sm text-ok-foreground empty:sr-only", className)}>
      {text}
    </p>
  );
}
