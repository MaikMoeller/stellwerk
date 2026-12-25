import { X } from "lucide-react";
import { createContext, type ReactNode, use, useState } from "react";
import { m } from "../paraglide/messages.js";

// A message about something that ended after its page may have been left: it shows on top of
// whatever page is open, until it is closed.

const NoticeContext = createContext<(text: string) => void>(() => undefined);

export const useNotice = () => use(NoticeContext);

export function NoticeProvider({ children }: { children: ReactNode }) {
  const [text, setText] = useState<string>();
  return (
    <NoticeContext value={setText}>
      {text && (
        <div
          role="alert"
          className="flex items-start justify-between gap-3 rounded-lg border border-warn-border bg-warn py-2 pr-2 pl-4 text-warn-foreground"
        >
          <span className="py-1.5">{text}</span>
          <button
            type="button"
            aria-label={m.notice_close()}
            onClick={() => setText(undefined)}
            className="grid size-9 shrink-0 cursor-pointer place-items-center rounded-md hover:bg-hover pointer-coarse:size-11"
          >
            <X className="size-4" aria-hidden="true" />
          </button>
        </div>
      )}
      {children}
    </NoticeContext>
  );
}
