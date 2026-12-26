import type { ActivityEvent } from "../api/types";
import { m } from "../paraglide/messages.js";
import { modeLabel } from "./matrix";

type Names = { device: string; folder: string; text: string };

/** Changes of the configuration in the feed, by kind (crates/zentrale/src/audit.rs). */
const CHANGES: Record<string, (names: Names) => string> = {
  share: ({ device, folder, text }) =>
    m.event_share({ device, folder, mode: modeLabel(modeOf(text)) }),
  shares: ({ text }) => m.event_shares({ count: text }),
  folder_created: ({ folder }) => m.event_folder_created({ folder }),
  folder_renamed: ({ folder, text }) => m.event_folder_renamed({ folder, before: text }),
  folder_ignore: ({ folder }) => m.event_folder_ignore({ folder }),
  folder_versions: ({ folder }) => m.event_folder_versions({ folder }),
  folder_removed: ({ text }) => m.event_folder_removed({ folder: text }),
  copy_removed: ({ text }) => m.event_copy_removed({ folder: text }),
  reverted: ({ device, folder }) => m.event_reverted({ device, folder }),
  ignores_replaced: ({ device, folder, text }) =>
    m.event_ignores_replaced({ device, folder, path: text }),
  agent_updated: ({ device }) => m.event_agent_updated({ device }),
  code_created: () => m.event_code_created(),
  device_renamed: ({ device, text }) => m.event_device_renamed({ device, before: text }),
  device_blocked: ({ device }) => m.event_device_blocked({ device }),
  device_unblocked: ({ device }) => m.event_device_unblocked({ device }),
  device_removed: ({ text }) => m.event_device_removed({ device: text }),
  token_created: ({ text }) => m.event_token_created({ token: text }),
  token_revoked: ({ text }) => m.event_token_revoked({ token: text }),
};

const modeOf = (text: string) =>
  text === "sendReceive" || text === "sendOnly" || text === "receiveOnly" ? text : "off";

/** The change in the UI's language, with the API token that made it; `undefined` for other events. */
export function describeChange(
  event: Pick<ActivityEvent, "kind" | "text" | "token">,
  names: Omit<Names, "text">,
): string | undefined {
  const text = CHANGES[event.kind]?.({ ...names, text: event.text });
  return text && event.token ? m.event_by_token({ text, token: event.token }) : text;
}
