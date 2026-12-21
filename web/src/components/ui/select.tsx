import { Check, ChevronDown } from "lucide-react";
import { Select as Primitive } from "radix-ui";
import { type ReactNode, useId } from "react";
import { cn } from "../../lib/utils";

export type SelectOption<T extends string> = { value: T; label: ReactNode; disabled?: boolean };

/**
 * Radix needs a non-empty value per item ("" means "nothing chosen" there); our callers may use
 * "" as a real choice, such as "server only" in the new-folder dialog.
 */
const EMPTY = "\u0000empty";
const encode = (value: string) => (value === "" ? EMPTY : value);
const decode = (value: string) => (value === EMPTY ? "" : value);

/**
 * A choice from a short list, in the app's look instead of the system's (light and dark, focus
 * ring, check on the chosen entry). Keyboard and touch come from Radix. `id` goes on the button,
 * so a `<label htmlFor>` (see `Field`) names it; without a label, pass `aria-label`.
 * `className` sizes the button, so it can grow in a flex row.
 */
export function Select<T extends string>({
  value,
  onValueChange,
  options,
  id,
  className,
  disabled,
  "aria-label": ariaLabel,
}: {
  value: T;
  onValueChange: (value: T) => void;
  options: readonly SelectOption<T>[];
  id?: string;
  className?: string;
  disabled?: boolean;
  "aria-label"?: string;
}) {
  // Named by the label and then by what it shows ("Sprache Deutsch"), so the name holds the
  // visible text (WCAG 2.5.3, label in name), as a native select's does.
  const ownId = useId();
  const triggerId = id ?? ownId;
  const labelId = `${triggerId}-label`;
  return (
    <Primitive.Root
      value={encode(value)}
      onValueChange={(next) => onValueChange(decode(next) as T)}
      disabled={disabled}
    >
      {ariaLabel && (
        <span id={labelId} hidden>
          {ariaLabel}
        </span>
      )}
      <Primitive.Trigger
        id={triggerId}
        aria-labelledby={ariaLabel ? `${labelId} ${triggerId}` : undefined}
        className={cn(
          "flex h-9 w-full min-w-0 cursor-pointer items-center justify-between gap-2 rounded-md border border-border-strong bg-background pr-2.5 pl-3 text-left text-sm pointer-coarse:h-11 disabled:cursor-default disabled:bg-subtle disabled:text-muted-foreground data-[state=open]:border-border-strong",
          className,
        )}
      >
        <span className="truncate">
          <Primitive.Value />
        </span>
        <Primitive.Icon asChild>
          <ChevronDown className="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        </Primitive.Icon>
      </Primitive.Trigger>
      <Primitive.Portal>
        {/* Below the button like a menu (popper), never wider than the screen, scrolling inside
            when the space below or above is short, as on a phone held sideways. */}
        <Primitive.Content
          position="popper"
          sideOffset={4}
          collisionPadding={8}
          className="z-[60] max-h-[var(--radix-select-content-available-height)] max-w-[calc(100vw-16px)] min-w-[var(--radix-select-trigger-width)] overflow-hidden rounded-md border border-border bg-background text-foreground shadow-lg"
        >
          <Primitive.Viewport className="p-1">
            {options.map((option) => (
              <Primitive.Item
                key={option.value}
                value={encode(option.value)}
                disabled={option.disabled}
                className="relative flex min-h-9 cursor-pointer items-center rounded py-1.5 pr-2.5 pl-8 text-sm outline-none select-none pointer-coarse:min-h-11 data-[disabled]:cursor-default data-[disabled]:text-muted-foreground data-[highlighted]:bg-muted"
              >
                <Primitive.ItemIndicator className="absolute left-2.5 inline-flex">
                  <Check className="size-4" strokeWidth={2.4} aria-hidden="true" />
                </Primitive.ItemIndicator>
                <Primitive.ItemText>{option.label}</Primitive.ItemText>
              </Primitive.Item>
            ))}
          </Primitive.Viewport>
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive.Root>
  );
}
