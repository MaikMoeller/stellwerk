import type { Device, Folder, Why, WhyItem } from "../../api/types";
import type { Action } from "../../lib/why";

/** Was die Zeilen über Ordner und Gerät wissen müssen. */
export type TreeContext = {
  why: Why;
  folder: Folder;
  device: Device;
  devices: readonly Device[];
  /** Alle eigenen Änderungen des Geräts im Ordner: So viele Dateien trifft eine Aktion. */
  ownChanges: number;
  /** Ob der Ordner auf dem Gerät wegen eines Fehlers angehalten ist. */
  stopped: boolean;
  /** Whether something was done about this change already; the device needs a moment for it. */
  settled: (item: WhyItem) => boolean;
  onDone: (action: Action) => void;
};
