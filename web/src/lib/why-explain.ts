import type { Device, Why, WhyItem } from "../api/types";
import { m } from "../paraglide/messages.js";
import type { ConflictCopy } from "./sync-files";
import { actionsFor, authorName, fileName } from "./why";

// Was mit einer nicht synchronen Datei los ist und was man tun kann, in Alltagssprache. Reine
// Funktionen; die Meldung von Syncthing steht nur klein dabei.

export type Explanation = {
  /** Das Problem in einem Satz. */
  problem: string;
  /** Was hilft, oder dass nichts zu tun ist. */
  advice: string;
  /** Was Syncthing gemeldet hat, im Wortlaut. */
  message?: string;
};

type Said = { device: string };

/** Fehler, die Syncthing oder das Betriebssystem meldet; der erste passende gilt. */
const FAILURES: readonly [RegExp, (said: Said) => string, (said: Said) => string][] = [
  [
    /used by another process|another process has locked|sharing violation|resource busy|text file busy/i,
    m.files_problem_in_use,
    m.files_advice_in_use,
  ],
  [/read-only file system/i, m.files_problem_read_only, m.files_advice_read_only],
  [/file name too long/i, m.files_problem_name_long, m.files_advice_name_long],
  [
    /filename is invalid|name is invalid|label syntax is incorrect/i,
    m.files_problem_name_invalid,
    m.files_advice_name_invalid,
  ],
  [
    /no connected device has the required version|peers who had this file went away/i,
    m.files_problem_no_source,
    m.files_advice_no_source,
  ],
  [
    /contains ignored files|directory has been deleted.*is not empty/i,
    m.files_problem_dir_left,
    m.files_advice_dir_left,
  ],
  [/modified but not rescanned/i, m.files_problem_modified, m.files_advice_nothing],
];

function failed(item: WhyItem, said: Said): Explanation {
  const message = item.message ?? undefined;
  if (item.failure === "noPermission" || /operation not permitted/i.test(message ?? "")) {
    const problem = item.server?.deleted
      ? m.files_problem_denied_delete(said)
      : m.files_problem_denied(said);
    return { problem, advice: m.files_advice_denied(said), message };
  }
  if (item.failure === "noSpace") {
    return { problem: m.files_problem_full(said), advice: m.files_advice_full(said), message };
  }
  const known = FAILURES.find(([pattern]) => pattern.test(message ?? ""));
  if (known) return { problem: known[1](said), advice: known[2](said), message };
  const problem = item.server?.deleted
    ? m.files_problem_failed_delete(said)
    : m.files_problem_failed(said);
  return { problem, advice: m.files_advice_failed(said), message };
}

/** Eine eigene Änderung des Geräts: Was gilt, entscheidet die Person mit den Knöpfen darunter. */
function own(item: WhyItem, why: Why, device: Device): Explanation {
  const said = { device: device.name };
  const problem = {
    localDeleted: m.files_problem_deleted,
    localOnly: m.files_problem_only_here,
    keptLocal: m.files_problem_changed,
  }[item.reason as "localDeleted" | "localOnly" | "keptLocal"](said);
  const actions = actionsFor(item, why);
  // Der Ordner steht dort inzwischen auf einem anderen Modus; die Änderung geht von selbst weiter.
  if (actions.length === 0) return explainDecided(device);
  const advice = choice(item)(said);
  return {
    problem,
    advice: actions.includes("useServer") ? advice : `${advice} ${m.files_advice_own_later(said)}`,
  };
}

/** Wozu die beiden Knöpfe führen: Bei zwei Ständen gilt überall der neuere, wie bei Konflikten. */
function choice(item: WhyItem) {
  if (item.reason === "localDeleted") return m.files_advice_deleted;
  if (item.reason === "localOnly") return m.files_advice_only_here;
  if (item.newer === "device") return m.files_advice_newer_device;
  return item.newer === "server" ? m.files_advice_newer_server : m.files_advice_changed;
}

/** Was dem Gerät fehlt, ohne dass es selbst etwas dazu gesagt hat. */
function unanswered(why: Why, device: Device): Explanation {
  const said = { device: device.name };
  // Eigene Änderungen und Fehler sehen für den Server genauso aus wie „kommt noch“.
  const problem = m.files_problem_unknown(said);
  if (!device.managed) return { problem, advice: m.files_advice_ask_phone(said) };
  return {
    problem,
    advice: why.deviceError ? m.files_advice_ask_later(said) : m.files_advice_ask_agent(said),
  };
}

/** Was noch kommt, oder warum nicht. */
function coming(
  item: WhyItem,
  why: Why,
  device: Device,
  devices: readonly Device[],
  stopped: boolean,
) {
  const said = { device: device.name };
  // Ein Gerät, das nur sendet, holt nie etwas (lib/model/folder_sendonly.go).
  if (why.mode === "sendOnly") {
    return { problem: m.files_problem_send_only(said), advice: m.files_advice_send_only(said) };
  }
  if (!device.online) {
    return { problem: m.files_problem_offline(said), advice: m.files_advice_online(said) };
  }
  if (stopped) return { problem: m.files_problem_stopped(said), advice: m.files_advice_stopped() };
  if (why.source === "server") return unanswered(why, device);
  const author = authorName(item.server?.changedBy ?? null, devices);
  const problem = {
    transferring: () => m.files_problem_transferring(said),
    waiting: () => m.files_problem_waiting(said),
    deletePending: () => m.files_problem_delete_pending({ ...said, author }),
    updating: () => m.files_problem_updating(said),
  }[item.reason as "transferring" | "waiting" | "deletePending" | "updating"]();
  return { problem, advice: m.files_advice_nothing() };
}

/** Das Problem einer Datei und was hilft; `stopped`, wenn der Ordner dort angehalten ist. */
export function explain(
  item: WhyItem,
  why: Why,
  device: Device,
  devices: readonly Device[],
  stopped = false,
): Explanation {
  const said = { device: device.name };
  switch (item.reason) {
    case "keptLocal":
    case "localDeleted":
    case "localOnly":
      return own(item, why, device);
    case "ignored":
      return { problem: m.files_problem_ignored(said), advice: m.files_advice_ignored(said) };
    case "failed":
      return failed(item, said);
    default:
      return coming(item, why, device, devices, stopped);
  }
}

/** Nach dem Klick auf einen der Knöpfe, bis das Gerät nachgekommen ist. */
export const explainDecided = (device: Device): Explanation => ({
  problem: m.files_problem_decided({ device: device.name }),
  advice: m.files_advice_nothing(),
});

/** Eine Konfliktkopie: Liegt sie auch auf dem Server, zeigt die Seite „Konflikte“ beide. */
export function explainCopy(copy: ConflictCopy, onServer: boolean, device: Device): Explanation {
  const said = { device: device.name, original: fileName(copy.original) };
  return {
    problem: m.files_problem_conflict(said),
    advice: onServer ? m.files_advice_conflict() : m.files_advice_conflict_there(said),
  };
}
