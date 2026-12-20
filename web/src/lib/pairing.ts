import type { Enrollment } from "../api/types";

export type Os = "linux" | "windows" | "macos";

const RELEASES = "https://github.com/Speicherstadt/stellwerk/releases/download";

/**
 * The one command shown for a pairing code. The install script comes from the GitHub release
 * of the Zentrale's own version, not from the Zentrale: a device that does not trust the
 * Zentrale's certificate yet (a private CA) can still fetch it, and the CA's fingerprint lets
 * the agent trust that CA (installer/install.sh). Windows needs PowerShell; the dialog says so.
 */
export function pairCommand(os: Os, origin: string, enrollment: Enrollment): string {
  const ca = enrollment.caSha256;
  const args =
    os === "windows"
      ? [origin, enrollment.code, ca && `-CaSha256 ${ca}`]
      : [origin, enrollment.code, ca && `--ca-sha256 ${ca}`];
  return installCommand(os, enrollment.version, args);
}

/**
 * The command that updates a paired agent by hand: the install script of the Zentrale's version
 * without a code keeps the pairing and replaces the agent (installer/install.sh). Needed once for
 * agents before v0.1.12, which cannot update themselves, and always on Windows.
 */
export function updateCommand(os: Os, origin: string, version: string): string {
  return installCommand(os, version, [origin]);
}

function installCommand(os: Os, version: string, args: (string | null)[]): string {
  const base = `${RELEASES}/v${version}`;
  const rest = args.filter(Boolean).join(" ");
  if (os === "windows") return `& ([scriptblock]::Create((irm ${base}/install.ps1))) ${rest}`;
  return `curl -fsSL ${base}/install.sh | sh -s -- ${rest}`;
}
