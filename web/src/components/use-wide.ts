import { useSyncExternalStore } from "react";

/** Wie Tailwinds `sm`. */
const wide = () => window.matchMedia("(min-width: 40rem)");

function subscribe(changed: () => void) {
  const media = wide();
  media.addEventListener("change", changed);
  return () => media.removeEventListener("change", changed);
}

/** Ob der Bildschirm mindestens so breit ist wie ein kleines Tablet. */
export const useWide = () => useSyncExternalStore(subscribe, () => wide().matches);
