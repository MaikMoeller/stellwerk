import type { Device, Folder, Why } from "../../api/types";
import type { Action } from "../../lib/why";

/** Was die Zeilen über Ordner und Gerät wissen müssen. */
export type TreeContext = {
  why: Why;
  folder: Folder;
  device: Device;
  devices: readonly Device[];
  /** Alle eigenen Änderungen des Geräts im Ordner: So viele Dateien trifft eine Aktion. */
  ownChanges: number;
  /** Was auf dieser Seite schon getan wurde; das Gerät braucht danach einen Moment. */
  done: Action | undefined;
  onDone: (action: Action) => void;
};
