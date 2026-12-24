import type { Conflict, Device, Folder } from "../api/types";
import { ConflictCard } from "./conflict-card";
import { More, usePaged } from "./paged";
import { ResolveAll } from "./resolve-all";

/** So viele Konflikte auf einmal: Jeder lädt beide Fassungen und vergleicht sie. */
const PAGE = 10;

/** Die Konflikte eines Ordners. */
export function ConflictList({
  folder,
  conflicts,
  devices,
}: {
  folder: Folder;
  conflicts: readonly Conflict[];
  devices: readonly Device[];
}) {
  const { shown, next, more } = usePaged(PAGE, conflicts);
  return (
    <>
      <ResolveAll folder={folder} conflicts={conflicts} />
      {conflicts.slice(0, shown).map((conflict) => (
        <ConflictCard key={conflict.path} folder={folder} conflict={conflict} devices={devices} />
      ))}
      <More next={next} more={more} />
    </>
  );
}
