import { cleanup } from "@testing-library/react";
import { afterEach } from "vitest";
import { overwriteGetLocale } from "./paraglide/runtime.js";

// The tests check German texts; jsdom would pick the language from its English navigator.
overwriteGetLocale(() => "de");

afterEach(cleanup);

// jsdom lacks what Radix Select calls while its list is open (ui/select.tsx).
Element.prototype.scrollIntoView ??= () => undefined;
Element.prototype.hasPointerCapture ??= () => false;
Element.prototype.releasePointerCapture ??= () => undefined;
