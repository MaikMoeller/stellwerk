import { RefreshCw } from "lucide-react";
import { cn } from "../lib/utils";

/** The app's mark: the arrows on the brand colour, the same in both themes. */
export function Brand({ size = "md" }: { size?: "md" | "lg" }) {
  return (
    <span className="flex items-center gap-2.5 text-strong">
      <span
        className={cn(
          "flex items-center justify-center rounded-lg bg-brand text-on-brand",
          size === "lg" ? "size-8" : "size-[30px]",
        )}
      >
        <RefreshCw className="size-[18px]" aria-hidden="true" />
      </span>
      <span
        className={cn(
          "font-bold tracking-[-0.02em]",
          size === "lg" ? "text-[22px]" : "text-[19px]",
        )}
      >
        {/* i18n-ignore: the product's name */}
        Stellwerk
      </span>
    </span>
  );
}
