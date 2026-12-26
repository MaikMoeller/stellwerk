import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import { overwriteGetLocale } from "./paraglide/runtime.js";

// The tests check German texts; jsdom would pick the language from its English navigator.
overwriteGetLocale(() => "de");

afterEach(cleanup);
// The tab keeps unsaved changes (lib/draft-store.ts); every test starts without.
afterEach(() => sessionStorage.clear());

// jsdom knows no media queries: every test sees a wide screen, unless it says otherwise.
window.matchMedia ??= (media: string) =>
  Object.assign(new EventTarget(), { media, matches: true }) as MediaQueryList;

// jsdom lacks what Radix Select calls while its list is open (ui/select.tsx).
Element.prototype.scrollIntoView ??= () => undefined;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.releasePointerCapture ??= () => undefined;

// jsdom lays nothing out, so nothing ever changes its size (matrix.tsx).
window.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
