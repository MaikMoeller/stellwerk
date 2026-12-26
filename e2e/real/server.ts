import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import path from "node:path";
import { PASSWORD } from "./password";

// Starts the built server on the port given, with a fresh directory it removes at the end. Its
// Syncthing listens on 127.0.0.1 only, on a port the system picks.
const root = path.resolve(import.meta.dirname, "../..");
const binary =
  process.env.STELLWERK_BIN ??
  ["release", "debug"].map((p) => path.join(root, "target", p, "stellwerk")).find(existsSync);
if (!binary) throw new Error("build it first: cargo build -p stellwerk-zentrale");

const freePort = () =>
  new Promise<number>((resolve) => {
    const probe = createServer().listen(0, "127.0.0.1", () => {
      const address = probe.address();
      probe.close(() => resolve(typeof address === "object" && address ? address.port : 0));
    });
  });

const data = mkdtempSync(path.join(tmpdir(), "stellwerk-e2e-"));
const set = spawnSync(binary, ["--data-dir", data, "set-password"], { input: `${PASSWORD}\n` });
if (set.status !== 0) throw new Error(`set-password: ${set.stderr}`);

const hub = `tcp://127.0.0.1:${await freePort()}`;
const listen = `127.0.0.1:${process.argv[2]}`;
const server = spawn(
  binary,
  ["--data-dir", data, "--listen", listen, "--hub-listen", hub, "--lan-pairing", "false"],
  { stdio: "inherit" },
);
server.on("exit", (code) => {
  rmSync(data, { recursive: true, force: true });
  process.exit(code ?? 1);
});
for (const signal of ["SIGTERM", "SIGINT"] as const) process.on(signal, () => server.kill(signal));
