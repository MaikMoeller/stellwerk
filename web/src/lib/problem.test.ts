import { expect, it } from "vitest";
import { withHint } from "./problem";

it("says what to do about the usual errors", () => {
  expect(withHint("open /srv/x: permission denied")).toBe(
    "open /srv/x: permission denied. Gib dem Benutzer, unter dem Syncthing dort läuft, Schreibrechte, oder wähle einen anderen Pfad.",
  );
  expect(withHint("write: no space left on device")).toMatch(/Mach dort Platz/);
  expect(withHint("folder path missing")).toMatch(/Laufwerk/);
});

it("leaves an error it does not know as it is", () => {
  expect(withHint("something new.")).toBe("something new.");
});
