import type { Conflict, Device } from "../api/types";
import { ConflictCard } from "./conflict-card";
import { More, usePaged } from "./paged";

/** So viele Konflikte auf einmal: Jeder lädt beide Fassungen und vergleicht sie. */
const PAGE = 10;

/** Die Konflikte eines Ordners. */
export function ConflictList({
  folderId,
  conflicts,
  devices,
}: {
  folderId: string;
  conflicts: readonly Conflict[];
  devices: readonly Device[];
}) {
  const { shown, next, more } = usePaged(PAGE, conflicts);
  return (
    <>
      {conflicts.slice(0, shown).map((conflict) => (
        <ConflictCard
          key={conflict.path}
          folderId={folderId}
          conflict={conflict}
          devices={devices}
        />
      ))}
      <More next={next} more={more} />
    </>
  );
}
