import { X } from "lucide-react";
import { Dialog as Primitive } from "radix-ui";
import { type ComponentProps, type ReactNode, useRef } from "react";
import { cn } from "../../lib/utils";
import { m } from "../../paraglide/messages.js";

/** Open or not, held by a page that opens the dialog from more than one place. */
export type DialogState = readonly [open: boolean, setOpen: (open: boolean) => void];

export const Dialog = Primitive.Root;
export const DialogTrigger = Primitive.Trigger;
export const DialogClose = Primitive.Close;

export function DialogContent({
  className,
  title,
  description,
  children,
  ...props
}: ComponentProps<typeof Primitive.Content> & { title: string; description?: ReactNode }) {
  const opener = useRef<Element | null>(null);
  return (
    <Primitive.Portal>
      <Primitive.Overlay className="fixed inset-0 z-40 bg-backdrop" />
      <Primitive.Content
        className={cn(
          "fixed top-1/2 left-1/2 z-50 flex overscroll-contain max-h-[calc(100dvh-32px)] w-[calc(100vw-32px)] max-w-xl -translate-x-1/2 -translate-y-1/2 flex-col gap-5 overflow-y-auto rounded-xl border border-border bg-background p-6 shadow-xl",
          className,
        )}
        // The focus goes back to what opened the dialog, which need not be its own trigger.
        onOpenAutoFocus={() => {
          opener.current = document.activeElement;
        }}
        onCloseAutoFocus={(event) => {
          const from = opener.current;
          if (!(from instanceof HTMLElement) || !from.isConnected || from === document.body) return;
          event.preventDefault();
          from.focus();
        }}
        {...props}
      >
        <div className="flex items-start justify-between gap-4">
          <div className="flex flex-col gap-1">
            <Primitive.Title className="text-lg font-semibold">{title}</Primitive.Title>
            {description ? (
              <Primitive.Description className="text-sm text-muted-foreground">
                {description}
              </Primitive.Description>
            ) : (
              <Primitive.Description className="sr-only">{title}</Primitive.Description>
            )}
          </div>
          <Primitive.Close
            className="-mt-1 -mr-2 grid size-9 shrink-0 cursor-pointer place-items-center rounded-md hover:bg-muted pointer-coarse:size-11"
            aria-label={m.dialog_close()}
          >
            <X className="size-4" />
          </Primitive.Close>
        </div>
        {children}
      </Primitive.Content>
    </Primitive.Portal>
  );
}
