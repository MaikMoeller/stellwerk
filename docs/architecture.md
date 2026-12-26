# Architecture

How Stellwerk is built: its parts, how they talk to each other, how a change travels from a click
to the files on a device, and where the data lives. For using and running it, start with the
[User guide](user-guide.md) and [Installation](installation.md).

```mermaid
flowchart LR
    subgraph Server
        Z["Stellwerk server (zentrale)<br/>axum · SQLite · web UI"]
        H["Hub Syncthing<br/>data/hub, data/folders"]
        Z -- "engine: REST on 127.0.0.1" --> H
    end
    subgraph "Device (×n)"
        A["Agent"]
        S["Syncthing"]
        A -- "engine: REST on 127.0.0.1" --> S
    end
    B["Browser"] -- "/api, /api/ws" --> Z
    A -- "/api/agent/ws<br/>challenge · hello · desiredState · applied · status" --> Z
    S -- "sync port 22001, TLS" --> H
```

## Parts { #teile }

- **Server** (`crates/zentrale`): a single Rust binary with login, SQLite, the desired state of
  every device with a revision number, the connections to all agents, and the web UI.
- **Hub Syncthing** on the machine running the server: controlled by the Stellwerk server with the
  same code as the devices, a member of every folder, keeps versions.
- **Agent** (`crates/agent`) on every computer: starts its own Syncthing, brings its configuration
  to the desired state, reports status. Android phones run Syncthing-Fork without it
  ([Devices without an agent](#ohne-agent)).
- **`protocol`**: the messages and the desired state. Describes only devices, folders, modes and
  paths.
- **`engine`**: the only crate that knows about Syncthing.

The server never sends commands like “create folder X”, always “this is how it should look,
revision 42”. Applying is idempotent, so a device that was offline simply gets the current state.

## From click to files { #vom-klick-zu-den-dateien }

What happens when you set the cell *Photos × Laptop* to **Both** and click **Apply**:

```mermaid
sequenceDiagram
    participant UI as Web UI
    participant Z as Server (zentrale)
    participant H as Hub Syncthing
    participant A as Agent (laptop)
    participant S as Syncthing (laptop)
    UI->>Z: POST /api/shares (draft)
    Z->>Z: one transaction: write shares, revision 42 → 43
    Z->>Z: desired states for hub and devices (pure functions)
    Z->>H: Reconcile: share Photos with laptop
    Z->>A: desiredState, revision 43
    A->>S: Reconcile: create folder Photos at ~/Stellwerk/Photos, peer hub
    A->>Z: applied 43
    S->>H: connect, exchange index, transfer files
    Z-->>UI: update via /api/ws (revision, live status)
```

1. The UI sends the whole draft in one request. The server writes it and bumps the revision in the
   same SQLite transaction, so a revision is always a complete configuration.
2. From the stored configuration it derives one desired state per device and one for the hub
   (`desired.rs`). Nothing is diffed against the previous revision.
3. The hub is synced directly; every connected agent gets its new desired state. An agent that is
   offline gets the latest one when it connects, no matter what happened in between.
4. Each agent's reconciler compares its Syncthing's configuration with the desired state and makes
   only the API calls needed, then reports `applied` with the revision and any per-folder errors.
   The overview shows **waiting** for devices that have not yet applied the current revision.
5. Syncthing on the device and on the hub do the rest: connect, exchange indexes, transfer files.
   The monitors on both sides report progress, which arrives in the UI as live status.

## Protocol { #protokoll }

The agent opens a WebSocket to the server (`/api/agent/ws`); the messages are JSON with a `type`
field (`crates/protocol/src/messages.rs`).

| Direction | Message | Content |
|---|---|---|
| Server → agent | `challenge` | a fresh nonce |
| Agent → server | `hello` | public key, the one-time code on first contact; hostname, operating system, agent and Syncthing versions, Syncthing device ID; a signature over the nonce and all these fields (`hello_payload`) |
| Server → agent | `welcome` | the device's ID on the server |
| Server → agent | `desiredState` | revision, peers (device IDs and addresses), folders with ID, label, mode, path, versioning, ignore patterns, peers |
| Agent → server | `applied` | revision, per-folder errors, where ignore patterns that a new folder already had are kept |
| Agent → server | `status` | per folder: state, total files and bytes and those still needed, errors; whether the agent can update itself and explain (`can_update`, `can_explain`); on change, at most about once per second |
| Server → agent | `waiting` | LAN pairing: the agent is unknown and came without a code; the fingerprint of its key. The socket stays open until the UI decides |
| Server → agent | `browse` | the folder picker: a request ID and a path (empty for the home directory) |
| Agent → server | `listing` | the answer under the same ID: the directory, its parent, its subdirectories with name and path, the home directory and the file system roots; or why it could not be read |
| Server → agent | `search` | a request ID, a start path (empty for the home directory) and a name to search for |
| Agent → server | `matches` | the answer under the same ID: the start directory, the directories whose name contains every word of the search (shallower first, nothing below a match), and whether the search stopped early; or why it could not start |
| Server → agent | `outOfSync` | only to agents that report `can_explain`: a request ID, a folder, the paths the hub counts as missing there and a limit |
| Agent → server | `outOfSyncFiles` | the answer under the same ID: per file the local and the global version (size, time, who made it, deleted), whether it is a local change, ignored, needed or being transferred; the files that failed with Syncthing's message; the conflict copies in the folder on disk; whether the list was cut; or why it failed |
| Server → agent | `revert` | only to agents that report `can_explain`: a request ID and a folder that the device only receives |
| Agent → server | `reverted` | the answer under the same ID: where the agent put a copy of each file it gave up; or why it failed |
| Server → agent | `rejected` | why; the socket closes |

The desired state is always complete, never a diff: an agent that was offline for three days
simply gets the current state when it connects.

The server sends every connected agent a WebSocket ping every 30 seconds, also while it is waiting
for approval, and ends the session when nothing (not even a pong) has arrived for 90 seconds, so a
connection that silently dropped (standby, NAT timeout) doesn't keep a device “online”. The agent's
WebSocket library answers pings on its own.

## Pairing { #koppeln }

1. “Pair device” in the UI: the server creates a one-time code (valid for 15 minutes) and stores
   only its hash.
2. On the device: the command from the dialog fetches the install script for the server's version
   from the GitHub release (`installer/install.sh`, `install.ps1`), which downloads that release's
   agent and runs `stellwerk-agent join --server https://… <code>`. This creates an Ed25519 key and
   stores the server, key and code; `stellwerk-agent service install` starts the agent in the
   background. Behind your own CA, the command also contains the CA's fingerprint
   (`--ca-sha256`): `join` fetches the CA from the server's `/ca.crt`, keeps it only if the
   fingerprint matches, and trusts it for the connection from then on, the way a k3s join token
   pins its server's CA.
3. The agent answers the server's challenge with a hello signed with its key and containing the
   code. The server consumes the code and creates the device; the agent discards the code.
4. From then on, the agent signs in with its key alone. A blocked device is rejected. Running
   `join` again with a new code keeps the key: the server recognizes the device, lets it in as
   itself and marks the code as used, so the pairing dialog moves on.

**LAN pairing, without a code.** The server announces itself via mDNS as `_stellwerk._tcp`
(`crates/zentrale/src/discovery.rs`), with the TXT record `url` when `--public-url` is set.
`stellwerk-agent join` without `--server` listens for four seconds and takes the one server it
finds (`crates/agent/src/discover.rs`); without a code it shows the fingerprint of its key, the
first 8 bytes of the SHA-256 of the public key (`3F2A-91BC-04DE-77A1`). Its hello contains no code,
so the server answers with `waiting` and lists it under **Devices → Waiting devices**
(`crates/zentrale/src/waiting.rs`). Approve creates the device, and the connection continues as
after a code; Reject turns the key away until the server restarts. The list lives in memory, holds
at most 20 agents and forgets an agent that disconnects. `--lan-pairing false` turns announcing and
waiting off; agents without a code are then rejected.

The hub Syncthing listens on its own port (22001 by default, `--hub-listen`), so a Syncthing that
already runs on the machine keeps 22000. The devices dial the hub at `--hub-address`; the hub never
needs to reach the devices.

## Server { #zentrale }

### Data model { #datenmodell }

SQLite with migrations embedded in the binary (`crates/zentrale/migrations`).

| Table | Columns |
|---|---|
| `devices` | id, name, kind, os, public_key, syncthing_id, agent_version, syncthing_version, approved, created_at, last_seen, applied_rev, apply_errors (its reported errors, as long as it has them), managed (0: a phone without an agent; its `public_key` is `syncthing:<device ID>`, which no agent can sign with) |
| `folders` | id, label, syncthing_folder_id, ignore_patterns, versioning, encrypted_on_hub, created_at |
| `shares` | folder_id, device_id, mode, path (no row = “off”) |
| `reported_conflicts` | folder_id, path of the conflict copy, as long as it exists |
| `enrollments` | code_hash, expires_at, used_at, device_id |
| `config_rev` | a revision number, bumped in the same transaction as every change |
| `events` | at, device, folder, kind, text, token: the name of the API token that changed the configuration (activity log) |
| `admin`, `sessions` | login |
| `api_tokens` | id, name, scope, token_hash, created_at, last_used_at |

### Login and API { #login-and-api }

One admin with a password (argon2id), set with `stellwerk set-password` on the machine running the
server. Signing in sets a session cookie with HttpOnly and SameSite=Strict (Secure behind HTTPS)
and returns a CSRF token that the UI sends back in `X-CSRF-Token` with every change. Only hashes
of session tokens and pairing codes are stored.

Scripts and AI assistants use an API token instead (`Authorization: Bearer stw_…`, no CSRF token;
`crates/zentrale/src/api/access.rs`). Its scope decides what it may call: **Read** the endpoints
marked R below, **Manage** also those marked M. Everything else needs the login in the browser,
and a request with a token gets `403` there. A new password revokes every token.

| Endpoint | Does | Token |
|---|---|---|
| `GET /api/health` | `200` if database and hub Syncthing answer, otherwise `503`; no login | |
| `GET /api/session`, `POST /api/login`, `POST /api/logout` | login status, sign in, sign out | |
| `GET /api/overview` | revision, hub, devices (with online state), folders, shares | R |
| `POST /api/folders`, `PATCH /api/folders/{id}` | create; rename, set ignore patterns or how long the hub keeps versions (`versioning`, only with the browser login: shorter deletes old versions, off keeps no new ones); `400` for a name that is empty, longer than 100 characters or taken, ignoring case | M |
| `DELETE /api/folders/{id}` | remove a folder; with `?hubCopy=delete` also its copy on the hub, once the hub has dropped it (at most 30 s, otherwise it stays a leftover); the answer then says whether the copy is gone (`{"hubCopyDeleted": false}`) | |
| `GET /api/leftovers` | directories in the hub's folder directory that no folder uses, with their size | R |
| `DELETE /api/leftovers/{name}` | delete one, with everything in it | |
| `POST /api/shares` | apply a draft of modes and paths as one revision; `400` when two folders would share a directory on a device, or a new path on a device with an agent starts neither with `~` nor at a root (`share_paths.rs`) | M |
| `PATCH`/`DELETE /api/devices/{id}` | rename, block, unblock, remove a device | |
| `GET /api/devices/{id}/browse?path=` | the folder picker: a directory on a device that is online, asked of its agent (409 offline or without an agent, 504 no answer) | R |
| `GET /api/devices/{id}/search?q=&path=` | directories on a device that is online whose name matches `q`, below `path` (empty: the home directory); asked of its agent like `browse` | R |
| `POST /api/enrollments`, `POST /api/enrollments/status` | new pairing code, has a device used it yet | |
| `POST /api/waiting/{fingerprint}/approve`, `…/reject` | decide on a device waiting in the LAN | |
| `POST /api/phones` | add a phone without an agent by its Syncthing device ID (`syncthingId`, optional `name`), checked by the hub | |
| `DELETE /api/phones/pending/{syncthingId}` | forget a phone's knock at the hub | |
| `GET /api/folders/{id}/conflicts/content`, `POST …/conflicts/resolve` | both sides of a conflict, resolve it | |
| `GET /api/folders/{id}/versions`, `POST …/versions/restore` | versions on the hub, each file marked `deleted` when it is no longer in the folder; restore several in one call (`{ "versions": [{ "path", "versionTime" }] }`) | |
| `GET /api/folders/{id}/versions/content?path=&versionTime=`, `GET …/versions/file?path=&versionTime=` | one version and the file now in the folder, as UTF-8 text up to 256 KB; the version as a download (`attachment`) | |
| `GET /api/folders/{id}/devices/{device}/why?limit=` | why the folder is not at 100 % on the device: per file a reason, both versions and which is newer; the device's conflict copies (see [Files that are not in sync](#why-not-100)) | R |
| `POST /api/folders/{id}/devices/{device}/revert` | the device gives up its own changes in a folder it only receives | |
| `GET /api/folders/{id}/proton-prefixes` | Proton prefixes in the folder on the hub, for the ignore template ([User guide](user-guide.md#settings-rename-ignore-patterns-remove)) | R |
| `GET /api/events` | activity log | R |
| `GET /api/status` | live status of devices and hub | R |
| `GET /api/ws` | WebSocket with one message per change: revision, devices online, live status. The first is an `update` with everything; with `?patch=1` the later ones are a `patch`, whose `status` is a JSON merge patch (RFC 7386) to the one before, otherwise `update` again. `alive` after 20 s without one | |
| `GET`/`POST /api/tokens`, `DELETE /api/tokens/{id}` | list, create (the token appears in the response this one time), revoke API tokens | |
| `POST /mcp` | the MCP server (see below) | R/M |

Every change bumps the revision and sends the connected agents and the hub their new desired
state. A failed hub sync (hub API briefly unreachable, a rejected call) is retried after 1 second,
doubling up to a minute, until it works or a new revision arrives.

### Desired states { #soll-zustande }

`crates/zentrale/src/desired.rs` turns the stored configuration into one desired state per device
and one for the hub, as pure functions. The topology is a star:

- A device has the hub as its only peer and shares each of its folders with the hub;
- the hub has every approved device as a peer and keeps every folder under
  `<data>/folders/<Syncthing folder ID>`, in mode “Both”, with staggered versioning (one year by
  default), shared with every device that has the folder;
- Syncthing collects changes for 2 seconds before it reads them in (its default is 10), on the hub and
  on every device with an agent; a file that keeps changing, and deletions while other files still
  change, are read in after 60 seconds at the latest, as by default (`WATCHER_DELAY_S` and
  `WATCHER_TIMEOUT_S` in `crates/engine/src/syncthing_config.rs`);
- a blocked device gets no desired state and disappears from the hub's peers and folders;
- a phone without an agent gets no desired state either, only the hub's side: it is a peer of the
  hub and in the folders it has;
- a Syncthing device ID is one peer, even if two devices report it; the store rejects a device
  whose Syncthing ID already belongs to another;
- two devices that an older version stored with one ID in different spellings are one peer with the
  folders of both, and the activity log says so;
- a device whose stored Syncthing ID is invalid is left out on the hub, so that Syncthing does not
  refuse the folders it shares with others. IDs are checked and stored in their normal form
  whenever an agent signs in (`crates/engine/src/device_id.rs`).

## Devices without an agent { #ohne-agent }

Android phones join with the app [Syncthing-Fork](https://github.com/researchxxl/syncthing-android)
instead of the agent, so Stellwerk steers only the hub's side of them
(`crates/zentrale/src/phones.rs`, `api/phones.rs`, `crates/engine/src/peers.rs`):

1. The phone gets the hub's device ID from a QR code (the app's scanner fills in the ID only,
   `DeviceActivity.java`) and the hub's address typed in, since the hub runs without discovery.
2. It dials the hub, which turns the unknown device away and lists it in
   `GET /rest/cluster/pending/devices`. The hub's monitor reads that list and
   `GET /rest/system/connections` with every snapshot (also on `PendingDevicesChanged`), and the
   live status carries the knocks that are not a device yet as `pending`.
3. `POST /api/phones` checks the typed or knocked ID with the hub's `GET /rest/svc/deviceid`
   (check digits, canonical form; lib/protocol/deviceid.go) and stores a device with
   `managed = 0`. The next revision makes it a peer of the hub.
4. A share in the matrix adds the phone to the hub's folder; Syncthing offers it to the phone,
   which shows it as an invitation. `GET /rest/db/completion` says per folder and device whether
   the phone took it: `remoteState` `notSharing` while the invitation is open, `valid` once it
   announces the folder, and a disconnected phone that sent an index (`sequence` > 0) counts as
   accepted (lib/model/model.go). A phone that was connected already when the folder was shared
   sends no new cluster config until it accepts, so `unknown` while connected is open too. The UI
   shows `offered`, `accepted` or `unknown`.

Online and last seen come from the hub's connection; coming and going are logged as for agents.
Everything an agent does (folder picker, search, revert, self-update) answers `409` for a phone,
and the page of files that are not in sync rests on the hub's view. The phone's folder type and path are set in the
app; Syncthing has no setting on the hub that makes a device only send or only receive, so the
hub stays Both and its versions keep what a phone overwrites. Removing the device removes the peer
from the hub; the phone keeps knocking until the server is removed in the app.

## MCP server { #mcp-server }

`crates/zentrale/src/mcp`: the Stellwerk server answers the [Model Context
Protocol](https://modelcontextprotocol.io/specification) at `POST /mcp`, so assistants like Claude
Code can control it. Streamable HTTP in its simplest form: each POST carries one JSON-RPC message
and gets a JSON response (`202` for a notification); there are no sessions and no Server-Sent
Events, so `GET` and `DELETE` are `405`. It serves both eras of the protocol:

- **2026-07-28** without a handshake: every request carries its version and the client's
  capabilities in `params._meta`, and the headers `MCP-Protocol-Version`, `Mcp-Method` and, for
  `tools/call`, `Mcp-Name` must say what the body says (`400` with `-32020` otherwise, so a proxy
  that routes by header can't be fooled). An unknown version gets `400` with `-32022` and the
  versions the server speaks. It answers `server/discover`, `tools/list` and `tools/call`; every
  result has `resultType` and the server's identity in `_meta`, and `server/discover` and
  `tools/list` say how long a client may cache them. An unknown method is `404`.
- **2025-11-25 back to 2024-11-05** with `initialize`: `initialize`, `ping`, `tools/list` and
  `tools/call`, every answer `200`.

A request counts as 2026-07-28 when its `_meta` names a version or its `MCP-Protocol-Version`
header names one that older clients don't send.

Only API tokens get in (otherwise `401` with `WWW-Authenticate: Bearer`); `tools/list` shows a
token the tools of its scope. A request with an `Origin` from another host is rejected.

| Module | Does |
|---|---|
| `rpc` | JSON-RPC messages, errors, version negotiation, the answer to `initialize` |
| `modern` | protocol 2026-07-28: telling it apart, checking `_meta` and headers, `server/discover`, `resultType` and caching hints |
| `tools` | the tools with their annotations (`readOnlyHint`, `destructiveHint`) and what each calls on the server |
| `schemas` | the JSON schemas of the tools' arguments |
| `activity` | the activity feed for `list_activity`, with device and folder names |
| `views` | pure functions: devices and folders by ID or name, and a draft, checked against the configuration, with the paths it gets (the store's default for a new share) |
| `describe` | the draft in sentences, with the folder's size and how long the server keeps its versions |

`preview_shares` and `apply_shares` take the same draft: cells of folder, device, mode
(`sendReceive`, `sendOnly`, `receiveOnly`, `off`) and an optional path. The preview runs the same
checks and changes nothing; apply writes the cells that change in one revision through the same
store function as `POST /api/shares`. `update_folder` goes through the same store function as
`PATCH /api/folders/{id}`. The instructions sent with `initialize` and `server/discover` tell the
assistant the order: find, create, preview, ask, apply; and where to look when something does not
sync.

## Web UI { #weboberflache }

`web/`: React with TanStack Router (file-based routes), Query and Table, Tailwind 4 with design
tokens for light and dark, shadcn-style components on Radix, icons from lucide. The build swaps
the React runtime for [TanStack Redact](https://github.com/TanStack/redact) (a Vite plugin; the
code still imports from `react`), which renders synchronously and makes the initial JavaScript
about a third smaller; Vitest stays on React, the E2E tests run against the build with Redact. The
server's release build embeds `web/dist`; paths outside `/api` fall back to `index.html`. Text
files go out as gzip to browsers that take it; answers of the API are not compressed.

- **Overview**: devices online, folders, revision; the matrix of folders × devices. Changes
  collect in a draft (“3 unsaved changes.”) with a line on what each one does, and **Apply** sends it
  as one revision. The server's column
  is fixed: the hub keeps every folder. Cells of a device that is offline and has not yet applied
  the current revision show **waiting**.
- **Devices**: list with search and filter, rename, block, remove; waiting devices from the LAN;
  **Pair device** creates a code, shows the command per operating system and waits until the
  device shows up, then asks for its folders.
- **Folders**: mode and local path per device; versions as a tree with deleted files, a view next
  to the current file, download, and restore of one version or many files at once; conflicts side by
  side; rename, how long the hub keeps versions (off up to three years), ignore patterns (one per
  line, on every device and the hub), remove (keeping or deleting the copy on the hub); leftovers
  on the hub that no folder uses, with size and delete.
- **Conflicts**: every conflict, grouped by folder; **Resolve all** resolves one conflict
  after the other.
- **API tokens**: create a token for a script or an assistant (shown once, with the command that
  adds the MCP server to Claude Code), see when each was last used, revoke it.

The [User guide](user-guide.md) describes each page in detail.

German and English with Paraglide: texts in `web/messages/{de,en}.json`, compiled to typed
functions; the language follows the browser and can be switched in the sidebar (remembered in
local storage).

Light and dark: the color tokens in `src/styles.css` are `light-dark()` pairs, so the browser's
`color-scheme` picks them. The appearance switch in the sidebar (`src/lib/theme.ts`) pins them
with `data-theme="light"` or `"dark"` on `<html>` and remembers the choice in local storage;
without it, the system decides. Tailwind's `dark:` variant follows the same choice.
`/api/overview` returns the server's `version` for the sidebar.

Live updates come via `/api/ws` (see above); polling every 30 seconds is only the fallback. After 50
seconds without a message the UI takes the link for dead, says so and connects again; when
the browser is online again or its tab is shown, it does so at once if the link is down or has been
quiet for 25 seconds.
`src/api/types.ts` checks every response with Zod. `bun run dev:demo` starts the UI with fixtures
(`src/demo/`) without a server. The Playwright tests in `e2e/` and the screenshots
(`bun run screenshots` or **Actions → Update screenshots**) use the same demo mode, so they need
neither Rust nor Syncthing. What the demo cannot show, such as a lost connection or a failing
server, is tested in `e2e/tests/server/` with the real build; the tests answer its requests.

## Live status and activity { #live-status-und-aktivitat }

The engine's monitor (`crates/engine/src/monitor.rs`) long-polls Syncthing's `/rest/events` and
reads `/rest/db/status` afresh for the folders the events name, at most once per second. An event
that names no folder, such as a changed configuration or connection, makes it read every folder, and
so do events that Syncthing dropped and about 30 seconds without a full read: counting is costly for Syncthing in a folder with many files.

- Each agent sends the result as `status` over its WebSocket.
- The server watches the hub the same way, also reads who is connected and who knocked
  (`/rest/system/connections`, `/rest/cluster/pending/devices`), and reads `/rest/db/completion`
  for each folder and each device: how much of a folder a device has, known from its index, even while it is offline
  (“214 changes wait on the server”). Items changed locally in a Receive only folder also count as
  missing there, because Syncthing announces them as invalid with an empty version. Only the
  device itself can tell them apart, so its `status` also contains `need_items` and
  `local_changes`, and the UI shows “In sync, 1,903 local changes” instead of “Receiving”. Older
  agents leave both out; the UI then keeps the hub's numbers.
- When Syncthing cannot watch a folder (`watchError`, e.g. the limit of inotify), the status says so
  as `watch_error`, and the overview lists it under “Needs you”: changes then wait for the next scan.
- Changes arriving at the hub (`RemoteChangeDetected`, with the short ID of the device that made
  them) come through a request of their own, so a large sync does not push them out of Syncthing's
  buffer of 1,000 events. They are counted per device and folder over 30 seconds, deletions apart, and written to the
  activity log (“Laptop changed 18 files in Projects”), as are pairings, connections and disconnections.
- Changes to shares, folders, devices (renamed, blocked, removed) and API tokens are logged with the
  name of the API token that made them, `null` for the browser (`crates/zentrale/src/audit.rs`); more than five shares at once are one entry with their
  number.
- Also logged are a copy deleted on the server, a device that gave up its own changes, an agent
  update and a new pairing code (without the code).
- What the hub's Syncthing refuses three times in a row is logged as an error on the server, each
  error once until the hub has fully reached its desired state again, at most 21 entries, and once
  more after a restart (`crates/zentrale/src/hub_troubles.rs`).
- The activity log stays bounded, so neither time nor a paired device fills the disk: a text is
  cut to 1,000 characters, at most 20 of a device's current errors are listed one by one plus one
  line with the number of the others, and every 100th entry removes everything older than a year or
  beyond the newest 50,000 (`crates/zentrale/src/store/events.rs`).
- The database remembers what was reported, so an error or conflict that stays is logged once,
  also across restarts. Per device these are the listed errors with the folder's Syncthing ID;
  the log names the folder and shows only what Syncthing said (`crates/zentrale/src/activity.rs`); when one is fixed, a hidden one takes its place. For
  conflicts it is the path of every copy, as long as the copy exists; a folder without its
  `.stfolder` (not mounted) keeps its entries (`crates/zentrale/src/store/conflicts.rs`).
- When an agent reconnects before its old connection counts as lost, the end of the old one is not
  logged as offline.
- `last_seen` is written when a device connects, applies or disconnects, and every minute for all
  devices online, phones included (`crates/zentrale/src/presence.rs`), without a new revision.
- With `--webhook-url`, new conflicts, an agent's error, a stopped folder, a device away for longer than the set time,
  many files deleted at once and a server running out of space also go out as a small JSON by `POST` (`crates/zentrale/src/webhook.rs`). Each notice
  is its own task with a 10 s timeout, so a dead receiver only shows up in the log. Which devices
  were reported as away is kept in memory; the first check comes five minutes after the start, so
  that devices can reconnect. Format: [Reference](reference.md#webhook).
- More than five conflicts found in a folder at once are one entry (`conflicts`) and one notice with
  their number (`crates/zentrale/src/files.rs`).
- A folder that Syncthing stopped, on the hub or on a device that is online, goes into the activity
  log and to the webhook when two checks a minute apart find it, once until it runs again
  (`crates/zentrale/src/stopped.rs`, in memory).
- The free space where the hub keeps the folders is checked every minute (`crates/zentrale/src/disk.rs`);
  when it gets low, that goes into the activity log and to the webhook once.
- What a device could not apply stays in memory until its next `applied` and is part of the live
  status (`applyErrors`): per folder, or for the whole device. The UI shows it as an error.
- The UI gets everything via `/api/ws`: revision, devices online and the live state per change,
  throttled to 300 ms, with very many folders to four times what putting it together takes. After
  the first message only what changed is sent (`crates/zentrale/src/api/patch.rs`): with 50 devices
  in 200 folders the whole state is about 2.5 MB. A page from before an update of the server
  doesn't ask for that and gets everything every time. The status goes straight into the Query cache; a new
  revision or a new online state reloads the overview.

Syncthing keeps events for a mask only from its first request (lib/api/api.go, `getEventSub`),
which is why the monitor starts together with Syncthing.

## Conflicts and versions { #konflikte-und-versionen }

The hub keeps every folder in full, so both are handled there, and Syncthing carries the result to
every device (`crates/engine/src/files.rs`, `crates/zentrale/src/files.rs`).

- **Conflicts.** Syncthing names a conflict copy
  `name.sync-conflict-YYYYMMDD-HHMMSS-<short ID>.ext` (lib/model/folder_sendrecv.go). The server
  scans the hub's folders every 30 seconds, less often when a scan takes long, notes new conflicts in the activity log and shows both
  sides, with a line-by-line diff for text up to 256 KB. Syncthing's temporary files are not
  conflicts, and symbolic links are neither listed nor read, since a device could sync one that
  points anywhere on the machine. Conflicts are resolved on the hub's disk; the hub then rescans
  only the files that changed (`sub` of `POST /rest/db/scan`), in the background, and a failed
  rescan is only a warning in the server's log. Only one search runs at a time; resolving doesn't
  wait for it, but takes the conflict off the list at once and asks for another search:
  - keep the current file: the copy goes into the versions;
  - keep the copy: the current file goes into the versions, the copy gets its name;
  - keep both: the copy becomes `name.<device>.ext` next to the original.

  The discarded side is moved to `.stversions` with Syncthing's own naming
  (`name~YYYYMMDD-HHMMSS.ext`, lib/versioner/util.go), so it appears among the versions. A
  directory that has taken the original's name is never moved there; keeping the copy then fails.

  Both names carry a time without a zone. Syncthing writes and reads it as local time
  (`conflictName`; `ParseInLocation(…, time.Local)` in lib/versioner/util.go), and so does
  Stellwerk: the hub Syncthing runs with the server's environment, and the server takes the same
  zone with the offset valid at each time, daylight saving included
  (`crates/zentrale/src/local_time.rs`). It reads `TZ` as Go does: a zone name such as
  `Europe/Berlin` or a TZif file path; empty, or a POSIX rule Go cannot load, means UTC; without
  `TZ`, `/etc/localtime`. In the Docker image both are UTC.
- **Versions.** The hub keeps staggered versions, one year for a new folder; each folder can set
  another maximum age or none (`versioning`, `{ "type": "staggered", "max_age_days": 30 }` or
  `{ "type": "none" }`), and without versioning the list stays empty, since Syncthing then has no
  versioner to ask (lib/model/model.go, `errNoVersioner`). The UI lists them via
  `GET /rest/folder/versions`; a file is *deleted* when the hub's folder has no regular file at its
  path (or only through a linked directory). `POST /rest/folder/versions` restores many files in one call and archives each current file
  first. Before that the server checks every chosen version: its file must still be in
  `.stversions`, since Syncthing archives the current file before it looks for the version
  (`restoreFile`), and no directory on the way may be a symbolic link, since Syncthing follows one.
  Resolving a conflict checks the same. Checking and changing happen under one lock per folder,
  shared by resolving and restoring (`crates/zentrale/src/folder_locks.rs`), in a task of its own, so
  a request the browser gives up still finishes: two at once would both archive the current file, and
  only one would find what replaces it.

  Staggered versioning keeps the oldest version of a name and deletes each one too close to the one
  before it (lib/versioner/staggered.go, `toRemove`), so a version someone discarded on purpose could
  be gone after an hour. Before the current file is replaced by a conflict copy or an older version,
  the server therefore also hard-links (or copies) it to
  `.stversions/.stellwerk-kept/<time>/<path>`, with Syncthing's name for a version
  (`engine::files::keep_discarded`). As the only version of that path it stays until the maximum age,
  when Syncthing deletes it. The list shows it with its file, once. For a restore a copy of it goes
  where Syncthing looks, so that editing the restored file never changes the kept version. Its time is
  a past second without another version of the file, since path and time identify a version. Syncthing
  overwrites a version made in the same second (`archiveFile`), so a restore waits until that second
  is over. A folder without versions gets no second copy: nothing is thinned out there. If one of
  several chosen versions cannot be prepared, it is left as it is and named in the error; the others
  are restored.

  For the view and the download the server reads the version from `.stversions` itself
  (`crates/zentrale/src/versions.rs`): Syncthing lists a version with its tag read in local time
  and printed in it, so the clock reading of `versionTime` is the tag, and the name follows
  `TagFilename` (Go's `filepath.Ext`, where a leading dot starts the extension). Files such as `.env`
  that Stellwerk up to 0.5.0 archived as `.env~TAG` are found under that name, too. Neither the
  version nor the current file is read through a symbolic link, not even a directory on the way.

## Files that are not in sync { #why-not-100 }

A device below 100 % has reasons only the device itself fully knows. `GET /api/folders/{id}/
devices/{device}/why` asks the hub for what it counts as missing there (`/rest/db/remoteneed`) and,
when the device is online and its agent reports `can_explain`, the agent for its side
(`outOfSync`). The agent (`engine::out_of_sync::collect`) reads Syncthing's need list
(`/rest/db/need`: running and queued transfers first, each with its global version), the local
changes of a folder it only receives (`/rest/db/localchanged`), the failed files
(`/rest/folder/errors`) and the conflict copies on disk, and looks up both versions of a local
change or of a path only the hub named with `/rest/db/file` (at most 500 of them; beyond that the
answer is marked as cut; a path the device's index does not have yet is left to the hub's view). Local changes
come first, so they are never cut off by the mass of a large transfer; at most 5,000 files per
answer (`protocol::out_of_sync::MAX_FILES`).

`crates/zentrale/src/why.rs` turns both into one reason per file, a pure function with unit tests:
transferring, waiting, deletion pending, just finished, kept local (changed on a device that only
receives and counted as missing by the others, lib/model/folder_recvonly.go; see [Live
status](#live-status-und-aktivitat)), deleted locally, only on the device, ignored, failed (no
permission, no space, other). It compares the modification times, as Syncthing does when it settles
a conflict (lib/protocol/bep_fileinfo.go, `WinsConflict`), and maps short device IDs to devices or
the server. Without the agent's answer the reasons rest on the hub's view.

**Revert** (`POST …/revert`, agent message `revert`): Syncthing's `POST /rest/db/revert` resets the
versions of the local changes so the next pull replaces them, and deletes files only the device has
(lib/model/folder_recvonly.go, `revert`). It creates no conflict copies, and devices run without
versioning, so Syncthing deletes what it replaces (lib/model/folder_sendrecv.go,
`deleteItemOnDisk`). The agent therefore first hard-links, or copies where the file system has no
links, every changed or added file into `.stversions` under Syncthing's version name
(`engine::files::keep_copy`), all pages of `/rest/db/localchanged`; a symbolic link is kept as a
link, a directory needs no copy. It then lists the changes again and reverts only when every file
listed has its copy, so what Syncthing reads in meanwhile gets one too. A listed file that is not on
disk is rescanned; if it stays listed, the agent reverts nothing and reports an error. A second revert
of the same folder is refused while one runs. Syncthing never syncs `.stversions`. The folder's path comes from Syncthing's configuration, where `~` stays as
it was set; `engine::home` resolves it as Syncthing does (lib/fs/util.go, `ExpandTilde`). Setting the device to **Both**
instead sends its versions, and a conflict goes to the newer one, the other becoming a conflict
copy; both ways are tested against the pinned Syncthing in `crates/engine/tests/out_of_sync.rs`
and end to end in `crates/zentrale/tests/why.rs`.

## Agent { #agent }

`stellwerk-agent run` loads `agent.json`, starts its Syncthing (on first start it downloads the
pinned release), starts the monitor and connects to the server. It pings the server every 30
seconds and considers the connection lost when nothing at all has come back for 90 seconds, so a
connection that silently dropped (standby, NAT timeout) gets noticed; connecting and every message it
sends have the same limit.
A lost connection is retried after 1 second, doubling up to 30 seconds and starting over once the
server has welcomed the agent; after `rejected` it waits a minute. Syncthing keeps
running while the server is unreachable, so syncing with the hub continues with the last applied
state. Syncthing runs with `--no-restart`: if it exits (a crash or a restart requested through its
API), the agent exits with an error and the service manager restarts both. The server does the
same with the hub Syncthing and leaves the restart to Docker or systemd.

After an update, Syncthing may first migrate its databases, one per folder, before its API exists;
stopping it then rolls back the folder it is working on, and finished ones stay finished. The engine
(`process::start`) therefore waits up to 30 minutes for the API while Syncthing runs, and logs that
every minute. Server and agent can be stopped meanwhile and take their Syncthing with them: the
engine starts it with `STMONITORED`, without the monitor process that would otherwise run Syncthing
as its child and leave it behind when killed. The page Syncthing serves when a migration takes
longer than 5 seconds (`migratingAPI` in cmd/syncthing/main.go) answers every path with `200`, so
only a JSON answer to the ping counts as the API. The engine asks its own Syncthing directly, even
where `HTTP_PROXY` is set.

Syncthing writes its log into a pipe, and the engine copies it to `stellwerk-syncthing.log`
(`process/output_log.rs`), which starts over at 10 MB: Syncthing logs a line for every file it
syncs, and its own log rotation belongs to the monitor process. On Windows it runs without a console window.

The agent applies the desired state next to the connection (`crates/agent/src/applying.rs`), so a
slow Syncthing doesn't hold up the heartbeat. A state that arrives meanwhile waits for the running
attempt, and only the newest one follows. After errors the agent tries the last state again, after
10 seconds and then with doubling pauses up to an hour, because the server doesn't send it a second
time. It repeats `applied` only when the errors changed or are gone, so an error that stays fills
neither the activity log nor the webhook. For that the same error must always read the same: the
engine takes the random names of temporary files and the port of the API out of the texts
(`crates/engine/src/error.rs`).

Before applying a desired state, the agent adds the exclusions that other programs on the device
have listed in `ignore.d/` (`crates/agent/src/local_ignores.rs`, a merge with unit tests that is
passed the function that resolves links): each listed path in a folder becomes an anchored,
escaped pattern for exactly that path, placed before any line that could keep the file
(`engine::ignore::anchored_pattern`, tested against the pinned Syncthing in
`crates/engine/tests/anchored_ignores.rs`). The lists are reread every 10 seconds; a changed list
is applied to the last desired state as soon as two readings are the same. An unreadable list is an
error, never an empty one: without its exclusions the files would be synced.

**Directories on request** (`crates/agent/src/browse.rs`, `search.rs`): `browse` lists a
directory's subdirectories for the folder picker; `search` goes breadth-first from a start
directory and returns the directories whose name contains every word of the search as a word
start, in that order (“game of thrones” finds `Game.of.Thrones.S01`), without searching below a
match. It skips hidden directories, follows no symbolic links and stops after 8 levels, 50 matches
or 10 seconds, and says so (`truncated`). Both run outside the async runtime and side by side, so
a search holds up neither the folder picker nor a new desired state. A disconnected network drive may
never answer, so when the agent ends it doesn't wait for them (`runtime.rs`); an agent that doesn't know a
request leaves it unanswered, and after its timeout the server reports that the device did not
answer and its agent should be updated.

Its Syncthing listens on a random port on all interfaces, with discovery, relays and NAT traversal
off: the device dials the hub at the address from the desired state, and the hub, which has no
address for devices (`dynamic`), only accepts their connections.

**Service** (`crates/agent/src/service`): `service install` writes a definition for the binary it
runs from and for its data directory and starts it, or restarts an agent that is already running,
so a replaced binary takes over. The definitions are pure functions with unit tests
(`definitions.rs`); `linux.rs`, `macos.rs` and `windows.rs` install them:

| System | Definition | Started with |
|---|---|---|
| Linux | systemd user unit, `Restart=on-failure` | `systemctl --user enable`, `restart` |
| macOS | launchd agent with `RunAtLoad`, `KeepAlive` | `launchctl bootout`, `bootstrap gui/<uid>` |
| Windows | Task Scheduler task at logon and every minute, starts `stellwerk-agent-background.exe` unless it runs | stop file (below), `schtasks /Create /XML`, `/Run` |

systemd and launchd stop the agent with `SIGTERM`, on which it shuts down its Syncthing cleanly. A
Windows task cannot be ended with a signal, so `service uninstall`, and `service install` when an
agent is running, write a file `stop` into the data directory, which the running agent checks for
every second, and wait until the agent has exited before they remove or replace the task. A stop
file older than the agent's start is ignored, so a leftover from an interrupted uninstall cannot
stop a new agent. They disable the task first, so that it doesn't start the agent again meanwhile.

What starts a Windows agent again after an update or a crash is the task's trigger that repeats
every minute; with `IgnoreNew` it does nothing while the agent runs. The task's `RestartOnFailure`
is not relied on: reports say that Task Scheduler counts a run that ends with an error code as
completed. A self-update replaces only the programs, so at every start the background agent compares
the task with its own definition and replaces that of an older agent (`service/windows.rs`,
`refresh_task`), unless someone disabled the task.

A data directory belongs to one agent at a time (`lock.rs`, a file lock that the system releases
even after a crash). On Windows an agent that was ended hard may leave its Syncthing running, which
would keep every later one out of its home; holding the lock, the next agent ends a Syncthing whose
program and `--home` are both in its own data directory. If it cannot read either, or the agent that
started that Syncthing is still running (those up to v0.5.0 don't take the lock), it leaves it alone.
On Linux and macOS the service manager ends both. Where there is none, as with an agent in the
foreground that was killed, nobody reads the pipe of the Syncthing left behind any more, so it ends
with its next log line (SIGPIPE). Until then a new start fails and names the home that is still in
use; the engine never ends a Syncthing it did not start.

**Self-update** (`update.rs`, `update_windows.rs`, `updates.rs`, `trial.rs`): one time limit covers
the whole update, below the server's own. Two requests run one after the other, and the second
has nothing left to do if the first succeeded. Once the new program is in place the agent exits, whether
or not the connection that asked for it still exists. The previous program stays next to the new one,
and `update.json` in the data directory records the versions and counts the starts. A new version that
ends on its own five times in a row, without running for five minutes or for a minute after the
server's welcome, puts the previous one back. An agent that runs but cannot reach the server, or that
is stopped, has not failed. There is no way back when the two versions pin different Syncthing
versions: the older Syncthing refuses the newer one's configuration and doesn't know its database.
After going back, the agent updates again only when someone asks for it in the UI, so there is no
loop.

**Status, tray icon and `status`** (`crates/agent/src/status.rs`, `health.rs`, `text.rs`,
`status_file.rs`, `tray/`): `status.rs` holds what the agent knows beyond Syncthing's snapshot (the
connection to the server, the folder names from the desired state, the errors of the last apply),
written by `run.rs` and `session.rs` into a `watch` channel. `health.rs` turns status and snapshot
into the state of each folder and of the agent as a whole, and `text.rs` into German or English
text; both are pure and shared by the tray and `stellwerk-agent status`. `status_file.rs` writes
`status.json` into the data directory on every change and once a minute, and removes it when the
agent stops; `status` reads it and takes a file older than three minutes as a crashed agent. On
Linux, `tray/` reads status and snapshot, only on change, and shows them as a
StatusNotifierItem with a dbusmenu, directly on zbus: `view.rs` is the pure part, `icon.rs` draws
the pixmaps, `watcher.rs` registers with the panel whenever `org.kde.StatusNotifierWatcher`
appears on the session bus (`NameOwnerChanged`, no polling). The item has no `Activate` method,
since GNOME's AppIndicator extension and Plasma before 6.4 handle a menu-only item badly otherwise.
Without a session bus or a panel the task ends or waits, and the agent runs without it. The agent's
tasks (monitor, status file, tray) live in a `JoinSet`; when it ends, the agent waits for them to
stop before it removes `status.json`.

## Engine { #engine }

| Module | Does |
|---|---|
| `pin` | the pinned Syncthing version and the SHA-256 of each platform's release archive |
| `download` | fetches the archive once into a cache directory, verifies it, extracts binary and license |
| `process` | starts Syncthing with its own `--home`, GUI/API on 127.0.0.1 with a random port and a new API key; no auto-upgrade, no usage reporting |
| `client` | Syncthing's REST API: `/rest/config`, `/rest/config/{devices,folders}/{id}`, `/rest/db/scan`, … |
| `reconcile` | pure function: actual configuration + desired state → list of API calls |
| `apply` | runs those calls; the only side effects of reconciling |
| `monitor` | event stream, folder status, completion of other devices, incoming changes |
| `files` | conflict copies and versions in a folder on disk: find, parse, resolve, archive, keep a copy |
| `out_of_sync` | the files that keep a folder from being complete on this device; revert after keeping a copy of each local change |
| `peers` | other Syncthings as this one sees them: connections, devices that knocked, device ID check by Syncthing |
| `device_id` | pure function: checks a device ID and gives its normal form, without asking Syncthing |

### Reconciler { #reconciler }

1. Read `GET /rest/config` and the own device ID.
2. Compare with the desired state: add missing devices and folders, change differing ones, remove
   those no longer wanted. The own device is never removed.
3. Write the changes with `PUT`/`DELETE` to `/rest/config/devices/{id}` and
   `/rest/config/folders/{id}`, devices before the folders that name them; then the ignore patterns
   with `POST /rest/db/ignores?folder={id}` where they differ from `GET` (blank lines and
   surrounding whitespace don't count, since Syncthing trims them too). A new folder always gets
   its patterns written, even none, so a `.stignore` lying in its directory doesn't stay in effect.
   It is added paused and shared with nobody, and started only once its patterns are written: a
   folder that runs before that is scanned at once, with the files it should leave out. When one of
   these steps fails, the rest is left out for this folder, and the next attempt goes on from there,
   also after the agent ended in between. While the folder waits, its status is an error saying so;
   with patterns that cannot be set it waits until they are corrected. The reconciler never pauses a
   folder that runs at its path, and a refused step doesn't keep its other changes from it. A folder that
   somebody paused in Syncthing by hand is started again: Stellwerk has no pausing. Agents up to
   v0.5.1 don't know `paused`, but they see the missing devices and start a waiting folder as well.
   Before a folder is added, a `.stignore` with other patterns in its directory is copied to
   `replaced-ignores/` in Syncthing's home (`apply/keep_ignores.rs`). It is read from the disk, for
   at most 30 seconds: if the copy fails, the folder is not added, and the next attempt tries again. A
   folder with a new path is removed at the old one before that, because there it would miss patterns
   added since; until the copy succeeds it is not synced at all. The
   agent reports the copy once, for the activity log. If the connection drops just then, only the
   agent's log and the directory show it, and for the server's own Syncthing only the server's log and
   the directory do.
   Syncthing also accepts patterns it cannot read, with `200` and an `error` in the answer, and then
   stops the folder. The engine reports that as an error and writes the patterns again with every
   attempt, so the error stays until they are corrected.

A folder with a new path is removed and added again, so Syncthing starts with a fresh index instead
of treating the files at the old path as deleted. The reconciler changes only configuration;
removing a folder leaves its files alone.

| Mode | Syncthing folder type |
|---|---|
| Both | `sendreceive` |
| Send only | `sendonly` |
| Receive only | `receiveonly` |
| Off | folder not present on the device |

## Roadmap { #roadmap }

| Phase | Content | Milestone |
|---|---|---|
| 0 · Spike ✅ | Engine starts Syncthing, reconciler applies a fixed desired state | Integration test “file from A arrives on B” is green |
| 1 · MVP ✅ | Server with SQLite, agent over WebSocket, pairing with one-time code, hub Syncthing, matrix and device list in the UI | Test with 3 nodes and a device that is offline green (`crates/zentrale/tests/phase1_gate.rs`), own devices in daily use for a week (open) |
| 2 · Comfort ✅ | Live status, activity, conflicts on the hub, versions, ignore patterns, German and English | E2E green, conflict and restore in the integration test (`crates/zentrale/tests/phase2_gate.rs`) |
| 3 · Distribution | Docker image and Quadlet ✅, LAN discovery ✅, agent as a service and Windows installer ✅, CI on Linux, Windows and macOS ✅; agent self-update on Linux, macOS and Windows ✅ | v1.0 released via `release.yml` |
