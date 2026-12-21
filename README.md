<div align="center">

<h1>Stellwerk: central web UI for Syncthing – keep files up to date on every computer, managed from one place</h1>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshot-dark.png">
  <img src="docs/screenshot.png" alt="Stellwerk overview: a matrix of folders and devices showing which device sends, receives or doesn't have each Syncthing folder, with a draft of two changes still to be applied" width="900">
</picture>

**Central web UI for Syncthing on your server: open source, no cloud and no file server.**

Project folders, templates and plans in the office and on the laptop at the construction site. You decide once who
gets which folder, without clicking “accept” on every computer.

![Status: Beta](https://img.shields.io/badge/Status-Beta-orange)
[![CI](https://github.com/Speicherstadt/stellwerk/actions/workflows/ci.yml/badge.svg)](https://github.com/Speicherstadt/stellwerk/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/Speicherstadt/stellwerk?logo=github&label=release)](https://github.com/Speicherstadt/stellwerk/releases/latest)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0-blue)](LICENSE)
[![Docs](https://img.shields.io/badge/Docs-speicherstadt.org%2Fstellwerk-4f46e5?logo=zensical&logoColor=white)](https://speicherstadt.org/stellwerk/)
[![Docker Pulls](https://img.shields.io/docker/pulls/tristanteu/stellwerk?logo=docker&logoColor=white)](https://hub.docker.com/r/tristanteu/stellwerk)

[Why?](#why-stellwerk) •
[Features](#features) •
[Quick start](#quick-start) •
[FAQ](#faq) •
[Documentation](https://speicherstadt.org/stellwerk/) •
[Development](#development)

🖱️ **[Try the demo](https://speicherstadt.org/stellwerk/demo/)**: with sample data, in your browser, no installation •
🖼️ **[Tour in pictures](https://speicherstadt.org/stellwerk/)**

<sub>Deutsch: Dateien auf allen Rechnern im Betrieb aktuell halten, ohne Cloud und ohne Fileserver. Eine zentrale Weboberfläche für Syncthing auf deinem eigenen Server legt fest, welches Gerät welchen Ordner bekommt, und richtet beide Seiten automatisch ein, ohne auf jedem Rechner „annehmen“ zu klicken; der Server hält eine vollständige Kopie jedes Ordners mit Versionen. Die App gibt es auf Deutsch und Englisch, die [Dokumentation](https://speicherstadt.org/stellwerk/) ist auf Englisch.</sub>

</div>

> [!WARNING]
> **Beta:** Stellwerk is still under heavy development. Make a backup before every update
> ([Backup and restore](https://speicherstadt.org/stellwerk/installation.html#sichern-und-wiederherstellen)).

## Why Stellwerk?

*Stellwerk* is German for a railway signal box (interlocking): the one place from which all the points and
signals of a station are set. Stellwerk does that for your Syncthing folders and devices.

**All folders. All devices. One place.**

The office PC, the boss's laptop and the notebook at the construction site need the same plans,
templates and project folders. [Syncthing](https://syncthing.net) syncs folders directly between
computers, but has no central management: every device is set up in its own web UI, and every new
share has to be accepted on the other side.

**Who is it for?** Small businesses and teams who want neither a cloud subscription nor a file server
with VPN for this, and anyone who manages several computers, including their own.

- **Set up once, on the server**: pair a device, choose the folder, mode and path; both sides are
  set up automatically.
- **No standstill when a PC is off**: the server is a member of every folder and keeps a full copy,
  so changes reach a device as soon as it's back on.
- **Clear overview**: folders × devices as one matrix, the sync status at a glance.
- **Syncthing does the transfer**: proven and encrypted; Stellwerk only controls it.

## Features

Briefly by area; the details are on the linked page of the [documentation](https://speicherstadt.org/stellwerk/).

| Area | What Stellwerk does |
|---|---|
| 🗺️ [One matrix for everything](https://speicherstadt.org/stellwerk/user-guide.html#the-matrix) | Folders × devices, one click per cell for both directions, send only, receive only or off; you pick the folder on a PC by clicking through its directories; changes collect in a draft and go out as one numbered revision; a device that was off catches up as soon as it's back on |
| 🔗 [Pair without clicking on every PC](https://speicherstadt.org/stellwerk/user-guide.html#pair-device) | One command per device with a code that's valid for 15 minutes, also behind your own CA; on the LAN without a code via mDNS; the agent starts at login without admin rights on Linux, macOS and Windows and signs in with its own Ed25519 key; [Android phones](https://speicherstadt.org/stellwerk/user-guide.html#android-phone) join with Syncthing-Fork and a QR code, no agent, camera backup in one click; on Linux a [tray icon](https://speicherstadt.org/stellwerk/user-guide.html#tray-icon) shows whether it is connected and in sync; API tokens for scripts, read-only or with the permission to manage folders and shares |
| 🤖 [Claude and other assistants (MCP)](https://speicherstadt.org/stellwerk/user-guide.html#claude-code-and-other-assistants-mcp) | Built-in MCP server at `/mcp`: the assistant searches the device for the folder by name, creates the folder and shows a preview with its size; only a token with manage permission can apply, devices, pairing and deleting stay reserved for login in the browser |
| 🔍 [Why not 100 %?](https://speicherstadt.org/stellwerk/user-guide.html#why-not-100) | A click on a percentage says in one sentence what is going on and whether you have to act, then counts the files by reason and lists them by directory, with both versions and which one is newer; a device that only receives and changed files itself keeps its version or takes the server's, with a copy kept on the device |
| 🗄️ [The server has everything](https://speicherstadt.org/stellwerk/user-guide.html#overview) | Full copy of every folder with versions for one year; live status per folder and device and an activity log; [conflicts](https://speicherstadt.org/stellwerk/user-guide.html#conflicts) side by side with a diff, every older version can be viewed, downloaded and restored, deleted files and whole directories in one step; German and English, light and dark (or like the system), switched in the sidebar; the agent's own Syncthing never touches one you already run |

## Screenshots

<table>
  <tr>
    <td width="50%"><a href="docs/screenshot-devices.png?raw=true"><img src="docs/screenshot-devices.png" alt="Device list with devices online and offline, the folders on each device and the agent version"></a><br><sub><b>Devices</b>: online or offline, their folders and the agent version</sub></td>
    <td width="50%"><a href="docs/screenshot-pairing.png?raw=true"><img src="docs/screenshot-pairing.png" alt="Pairing dialog with the command for the agent and a one-time code, waiting for the new device"></a><br><sub><b>Pair device</b>: one command with a one-time code</sub></td>
  </tr>
  <tr>
    <td width="50%"><a href="docs/screenshot-folder.png?raw=true"><img src="docs/screenshot-folder.png" alt="Folder page with the mode and the local path of the folder on each device"></a><br><sub><b>Folder</b>: mode and local path on each device</sub></td>
    <td width="50%"><a href="docs/screenshot-conflict.png?raw=true"><img src="docs/screenshot-conflict.png" alt="A Syncthing conflict side by side with a line-by-line diff and the choice to keep one or both versions"></a><br><sub><b>Conflict</b>: both versions side by side, keep one or both</sub></td>
  </tr>
</table>

## Stellwerk and the alternatives

Stellwerk is made for an admin who wants to sync all devices, whether at work or their own, through
their own server.

| | What it is | How Stellwerk differs |
|---|---|---|
| [Syncthing](https://syncthing.net) alone | Peer-to-peer sync, set up on every device | one place to set up all devices, a server that is always in every folder |
| [Resilio Sync](https://www.resilio.com) with Management Console | Sync with central management | open source and free; no commercial license needed |
| [Seafile](https://www.seafile.com) | self-hosted server for sync and sharing with its own clients | uses Syncthing; normal folders on every device, no storage format of its own |
| [Nextcloud](https://nextcloud.com) | self-hosted cloud suite with file sync | only does sync; direct transfer on the LAN via Syncthing |
| [SyncWings](https://forum.syncthing.net/t/syncwings-web-ui-for-syncthing-filestash-single-or-multi-user-easy-file-management-looking-for-testers/25202) | web file manager on Syncthing instances | manages the Syncthing on every device, not just on the server |

## Quick start

Stellwerk runs as one container (`tristanteu/stellwerk`, amd64 and arm64) on a Linux server with Docker or Podman:
a NAS, a mini PC, a Raspberry Pi 4/5, a VPS. Devices: Linux, Windows and macOS.

No server or IT of your own? Stellwerk is available [hosted](https://speicherstadt.org/stellwerk/hosted.html) on request or through an IT service provider from the [partner program](https://speicherstadt.org/partner/).

Pick the way that suits your server:

- **Docker Compose:** a `compose.yaml` with the image, ports 8080 (web UI and agents) and 22001
  (the hub's sync port) and `STELLWERK_HUB_ADDRESS`, the address at which your devices reach the server; then
  `docker compose up -d` and set the password with `stellwerk set-password`. The file and commands are in
  [Getting started](https://speicherstadt.org/stellwerk/getting-started.html), running behind HTTPS in
  [Docker Compose](https://speicherstadt.org/stellwerk/installation.html#docker-compose).
- **Podman Quadlet or binary:** [Podman Quadlet](https://speicherstadt.org/stellwerk/installation.html#podman-quadlet)
  and [Server as a binary](https://speicherstadt.org/stellwerk/installation.html#zentrale-als-programmdatei).
- **From an agent:** give Claude Code or another coding agent this repository and SSH access to your
  server and say: “Set up Stellwerk on my server, following the [installation guide](https://speicherstadt.org/stellwerk/installation.html).”
  Once it's running, add the server's MCP server to Claude Code with the command shown when you create a token,
  and then say “Sync Game of Thrones from the NAS to my laptop”.

Then open the web UI (e.g. `http://nas.local:8080`), click **Pair device** and run the one command shown
on each device in a terminal, as a normal user. It downloads the agent, pairs it and starts it. On Windows
the dialog shows the same as a PowerShell command; there is also an installer that asks for the address and
code. Reverse proxy with HTTPS, backups and updates are in the
[installation guide](https://speicherstadt.org/stellwerk/installation.html).

> **Before v1.0**: every [release](https://github.com/Speicherstadt/stellwerk/releases) publishes
> the image `tristanteu/stellwerk` and includes the agents. Everything works and is tested on Linux,
> Windows and macOS, including the agents updating themselves from the UI
> ([Roadmap](https://speicherstadt.org/stellwerk/architecture.html#roadmap)).

## FAQ

<details>
<summary><b>Does it change my existing Syncthing?</b></summary>

No. The agent brings its own Syncthing with its own configuration and its own ports and
leaves a Syncthing you already run alone.
</details>

<details>
<summary><b>Can I include devices with plain Syncthing, such as a phone?</b></summary>

Android phones, yes: they run the app [Syncthing-Fork](https://github.com/researchxxl/syncthing-android)
without the agent. You scan the server's QR code in the app, accept the phone in Stellwerk and the
folders in the app, and with one click its camera goes to the server
([Adding an Android phone](https://speicherstadt.org/stellwerk/user-guide.html#android-phone)).
Other plain Syncthing installations and iOS are not supported.
</details>

<details>
<summary><b>Does it run on a Synology, on Unraid or on a Raspberry Pi?</b></summary>

Anywhere Docker or Podman runs on Linux with amd64 or arm64: a Raspberry Pi 4 or 5 with a
64-bit system, Unraid, a Synology with Container Manager. The server needs space for a
full copy of every folder.
</details>

<details>
<summary><b>Do the devices need admin rights or open ports?</b></summary>

No. The agent runs as a normal user and starts at login; the devices only connect
outward to the server. Only the server needs two open ports: the web port (behind HTTPS) and
the hub's sync port.
</details>

<details>
<summary><b>Is my data encrypted?</b></summary>

In transit, yes: Syncthing encrypts every transfer with TLS and only accepts known
devices; the web UI and the agents' connection go through your HTTPS proxy. On the
server, the hub keeps a normal copy of every folder, so protect the server like the devices.
Details in [Security](https://speicherstadt.org/stellwerk/security.html).
</details>

<details>
<summary><b>What happens if the server goes down?</b></summary>

The devices keep their files and their last configuration. Changes wait on each device
and are synced as soon as the server is back.
</details>

## Documentation

Everything in detail, with search: **[speicherstadt.org/stellwerk](https://speicherstadt.org/stellwerk/)**. To start,
[Getting started](https://speicherstadt.org/stellwerk/getting-started.html); to look things up, the
[Reference](https://speicherstadt.org/stellwerk/reference.html) (every option, every port, every file and every limit)
and [Troubleshooting](https://speicherstadt.org/stellwerk/troubleshooting.html); for background,
[Security](https://speicherstadt.org/stellwerk/security.html) and
[Architecture](https://speicherstadt.org/stellwerk/architecture.html).

## Development

[![Rust](https://img.shields.io/badge/Rust-axum-b7410e?logo=rust&logoColor=white)](https://www.rust-lang.org)
[![TypeScript](https://img.shields.io/badge/TypeScript-3178c6?logo=typescript&logoColor=white)](https://www.typescriptlang.org)
[![React](https://img.shields.io/badge/React-149eca?logo=react&logoColor=white)](https://react.dev)
[![TanStack](https://img.shields.io/badge/TanStack-Router%20%7C%20Query-ff4154?logo=reactquery&logoColor=white)](https://tanstack.com)
[![Tailwind CSS](https://img.shields.io/badge/Tailwind%20CSS-06b6d4?logo=tailwindcss&logoColor=white)](https://tailwindcss.com)
[![Vite](https://img.shields.io/badge/Vite-646cff?logo=vite&logoColor=white)](https://vite.dev)
[![SQLite](https://img.shields.io/badge/SQLite-sqlx-003b57?logo=sqlite&logoColor=white)](https://github.com/launchbadge/sqlx)

Requires Rust (stable) and Bun.

```bash
git clone https://github.com/Speicherstadt/stellwerk && cd stellwerk
bun install && bun run dev:demo   # the UI with demo data, no server
cargo test                        # downloads the pinned Syncthing once and starts real instances
bun run e2e                       # Playwright against the UI in demo mode
```

Running a real server and an agent locally, the tests and releases:
[Development](https://speicherstadt.org/stellwerk/development.html).

| Package | Contents |
|---|---|
| `crates/protocol` | Messages between agent and server, desired state |
| `crates/engine` | Syncthing control and reconciler |
| `crates/agent` | `stellwerk-agent` on every computer |
| `crates/zentrale` | `stellwerk`: axum server, SQLite, the embedded UI |
| `web` | React UI, embedded in the server; colours and fonts from [`@firsttris/design`](https://github.com/firsttris/design), shared with Spielstand; `src/demo/` contains the demo data |
| `e2e` | Playwright tests against the UI in demo mode |

## Contributing

Issues and pull requests are welcome. A good bug report names the operating system, the
versions of Stellwerk and Syncthing and what the server showed. How a contribution comes about
and which checks run first: [Contributing](https://speicherstadt.org/stellwerk/mitwirken.html).

---

<div align="center">

⭐ **Like Stellwerk?** A [star on GitHub](https://github.com/Speicherstadt/stellwerk) helps others find it.

[Report a bug or suggest a feature](https://github.com/Speicherstadt/stellwerk/issues/new)

More open source apps for your own server, e.g. for accounting, mail, office documents and more: **[speicherstadt.org](https://speicherstadt.org)**

<sub>License: <a href="LICENSE">AGPL-3.0</a> · © Tristan Teufel and contributors · Mirror: <a href="https://git.speicherstadt.org/speicherstadt/stellwerk">git.speicherstadt.org</a><br>
Modified versions that you distribute or run for others must offer their source code under the AGPL.<br>
For IT service providers and hosting companies: <a href="https://speicherstadt.org/partner/">Partner program</a>.<br>
Stellwerk is not affiliated with the Syncthing Foundation, Resilio, Seafile, Nextcloud or SyncWings; the names are trademarks of their owners.</sub>

</div>
