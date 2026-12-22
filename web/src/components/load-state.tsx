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
