import { ArrowDown, ArrowUp, ArrowUpDown, Check } from "lucide-react";
import { DropdownMenu } from "radix-ui";
import { type KeyboardEvent, type PointerEvent, useId, useRef, useState } from "react";
import { type CellMode, MODES, modeLabel } from "../lib/matrix";

const MODE_ICON = { sendReceive: ArrowUpDown, sendOnly: ArrowUp, receiveOnly: ArrowDown };

export function ModeIcon({ mode }: { mode: CellMode }) {
  if (mode === "off") return null;
  const Icon = MODE_ICON[mode];
  return <Icon className="size-3.5" strokeWidth={2.4} aria-hidden="true" />;
}

const OPENING_KEYS = ["Enter", " ", "ArrowDown"];

/**
 * A cell's button and its menu: any mode is two clicks away. The button is here to stay, and the
 * menu comes once the button is focused or pressed: thousands of closed menus would take the
 * browser seconds at every live update. The button behaves as Radix' own trigger does.
 */
export function ModeMenu({
  mode,
  label,
  onSet,
  className,
}: {
  mode: CellMode;
  label: string;
  onSet: (mode: CellMode) => void;
  className: string;
}) {
  const [used, setUsed] = useState(false);
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const id = useId();
  const menuId = `${id}-menu`;
  const press = (event: PointerEvent) => {
    if (event.button !== 0 || event.ctrlKey) return;
    setUsed(true);
    setOpen(!open);
    // The menu takes the focus, not the button.
    if (!open) event.preventDefault();
  };
  const type = (event: KeyboardEvent) => {
    if (!OPENING_KEYS.includes(event.key)) return;
    setOpen(event.key === "ArrowDown" || !open);
    event.preventDefault();
  };
  return (
    <>
      <button
        ref={button}
        type="button"
        id={id}
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        title={label}
        className={className}
        // Already with the focus, so that the menu knows it was opened with a key.
        onFocus={() => setUsed(true)}
        onPointerDown={press}
        onKeyDown={type}
      >
        <ModeIcon mode={mode} />
        <span>{modeLabel(mode)}</span>
      </button>
      {used && (
        <DropdownMenu.Root modal={false} open={open} onOpenChange={setOpen}>
          {/* Only where the menu opens. */}
          <DropdownMenu.Trigger asChild>
            <span aria-hidden="true" className="pointer-events-none absolute inset-0" />
          </DropdownMenu.Trigger>
          <Options
            id={menuId}
            labelledBy={id}
            mode={mode}
            onSet={onSet}
            onLeave={() => button.current?.focus()}
          />
        </DropdownMenu.Root>
      )}
    </>
  );
}

function Options({
  id,
  labelledBy,
  mode,
  onSet,
  onLeave,
}: {
  id: string;
  labelledBy: string;
  mode: CellMode;
  onSet: (mode: CellMode) => void;
  /** Closed from inside; after a click elsewhere, the focus stays there. */
  onLeave: () => void;
}) {
  const outside = useRef(false);
  return (
    <DropdownMenu.Portal>
      <DropdownMenu.Content
        id={id}
        aria-labelledby={labelledBy}
        sideOffset={4}
        collisionPadding={8}
        className="z-50 min-w-40 rounded-md border border-border bg-background p-1 text-foreground shadow-lg"
        onInteractOutside={() => {
          outside.current = true;
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          if (!outside.current) onLeave();
          outside.current = false;
        }}
      >
        <DropdownMenu.RadioGroup value={mode} onValueChange={(next) => onSet(next as CellMode)}>
          {MODES.map((option) => (
            <DropdownMenu.RadioItem
              key={option}
              value={option}
              className="relative flex h-9 cursor-pointer items-center gap-2 rounded pr-2.5 pl-8 text-sm outline-none select-none pointer-coarse:h-11 data-[highlighted]:bg-muted"
            >
              <DropdownMenu.ItemIndicator className="absolute left-2.5 inline-flex">
                <Check className="size-4" strokeWidth={2.4} aria-hidden="true" />
              </DropdownMenu.ItemIndicator>
              <ModeIcon mode={option} />
              {modeLabel(option)}
            </DropdownMenu.RadioItem>
          ))}
        </DropdownMenu.RadioGroup>
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  );
}
