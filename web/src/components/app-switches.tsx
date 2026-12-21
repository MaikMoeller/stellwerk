import { Monitor, Moon, Sun } from "lucide-react";
import { useSyncExternalStore } from "react";
import { chooseTheme, currentTheme, subscribeTheme, type Theme } from "../lib/theme";
import { cn } from "../lib/utils";
import { m } from "../paraglide/messages.js";
import { getLocale, type Locale, locales, setLocale } from "../paraglide/runtime.js";

// A row of toggle buttons, as in Spielstand, Haul and Namarr: the chosen one raised on a sunken track
const group = "m-0 inline-flex min-w-0 gap-0.5 rounded-lg border border-line-2 bg-page p-0.5";
const segment = (on: boolean) =>
  cn(
    "inline-flex h-7 min-w-8 cursor-pointer items-center justify-center rounded-md px-2 text-xs font-medium text-muted-foreground hover:text-strong pointer-coarse:h-11 pointer-coarse:min-w-11",
    on && "bg-active text-strong",
  );

const LANGUAGE_NAMES: Record<Locale, string> = { de: "Deutsch", en: "English" };

/** DE | EN; Paraglide keeps the choice in the browser and reloads the page in the new language. */
export function LanguageSwitch() {
  const current = getLocale();
  return (
    <fieldset className={group}>
      <legend className="sr-only">{m.language()}</legend>
      {locales.map((locale) => (
        <button
          key={locale}
          type="button"
          lang={locale}
          aria-pressed={current === locale}
          title={LANGUAGE_NAMES[locale]}
          onClick={() => setLocale(locale)}
          className={cn(segment(current === locale), "font-mono uppercase")}
        >
          {locale}
        </button>
      ))}
    </fieldset>
  );
}

const themeOptions: { theme: Theme; label: () => string; Icon: typeof Sun }[] = [
  { theme: "auto", label: m.theme_auto, Icon: Monitor },
  { theme: "light", label: m.theme_light, Icon: Sun },
  { theme: "dark", label: m.theme_dark, Icon: Moon },
];

/** Auto | light | dark, next to the language and in the same style; kept in the browser. */
export function ThemeSwitch() {
  // Not useState: the shell mounts two switches, and both read the one theme on <html>
  const theme = useSyncExternalStore(subscribeTheme, () => currentTheme());
  return (
    <fieldset className={group}>
      <legend className="sr-only">{m.theme()}</legend>
      {themeOptions.map(({ theme: option, label, Icon }) => (
        <button
          key={option}
          type="button"
          aria-pressed={theme === option}
          title={label()}
          onClick={() => chooseTheme(option)}
          className={segment(theme === option)}
        >
          <Icon className="size-3.5" aria-hidden="true" />
          <span className="sr-only">{label()}</span>
        </button>
      ))}
    </fieldset>
  );
}

/** Language and theme side by side: in the sidebar's foot, the bar on small screens and the login card. */
export function Switches({ className }: { className?: string }) {
  return (
    <div className={cn("flex flex-wrap gap-2", className)}>
      <LanguageSwitch />
      <ThemeSwitch />
    </div>
  );
}
