import type { Live } from "../api/types";
import { errorMessage } from "../lib/errors";
import { m } from "../paraglide/messages.js";

/** In place of a page's data while it is loading or could not be loaded; both retry by themselves. */
export function LoadState({ error }: { error: Error | null }) {
  return error ? (
    <p role="alert" className="text-danger">
      {errorMessage(error)}
    </p>
  ) : (
    <p role="status" className="text-muted-foreground">
      {m.loading()}
    </p>
  );
}

/**
 * Why nothing is said about the state: it could not be loaded, and there is none from before. While
 * a lost connection only leaves an older state standing, the sidebar says so.
 */
export function StatusError({ live, error }: { live: Live | undefined; error: Error | null }) {
  if (live || !error) return null;
  return (
    <p
      role="alert"
      className="rounded-lg border border-danger/30 bg-danger-surface px-4 py-3 text-danger"
    >
      {m.status_failed({ error: errorMessage(error) })}
    </p>
  );
}
