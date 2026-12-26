# Reference

Every command, option, port and file, for looking things up. Options can also be set as environment
variables (in parentheses); an option on the command line wins over the variable.

## Server { #zentrale }

```text
stellwerk [OPTIONS]                       start the server (the default)
stellwerk set-password                    set the admin password
stellwerk backup <DIR>                    back up the database and the hub's identity to a new directory
stellwerk healthcheck                     exit 0 if the server at --listen is healthy (/api/health)
stellwerk fetch-syncthing <DIR>           download the pinned Syncthing to DIR and verify it
```

| Option | Default | What it does |
|---|---|---|
| `--data-dir` (`STELLWERK_DATA`) | `data` (`/data` in the image) | database, hub Syncthing and the hub's copy of every folder; for every command |
| `--listen` (`STELLWERK_LISTEN`) | `0.0.0.0:8080` | address of the web UI, the API and the agents' WebSocket |
| `--hub-listen` (`STELLWERK_HUB_LISTEN`) | `tcp://0.0.0.0:22001` | where the hub Syncthing accepts sync connections; applied at every start |
| `--hub-address` (`STELLWERK_HUB_ADDRESS`) | `tcp://<hostname>:<hub port>` | where the devices reach the hub; set it in a container and behind NAT |
| `--public-url` (`STELLWERK_PUBLIC_URL`) | – | the address the devices use for the web port, e.g. `https://sync.example.org`; announced in the LAN |
| `--lan-pairing` (`STELLWERK_LAN_PAIRING`) | `true` | announce the server via mDNS and let devices without a code wait for approval; `false` turns both off |
| `--syncthing` (`STELLWERK_SYNCTHING`) | download the pinned release | use this Syncthing binary instead (the image sets `/opt/syncthing/syncthing`) |
| `--ca-cert` (`STELLWERK_CA_CERT`) | – | the certificate (PEM) of a private CA behind the server's HTTPS; the first certificate in the file is served at `/ca.crt`, its fingerprint goes into the pairing command ([private CA](installation.md#behind-a-private-ca)) |
| `--webhook-url` (`STELLWERK_WEBHOOK_URL`) | – | send a notice to this `http`/`https` address on new conflicts, an error applying the configuration on a device, a folder that stopped, a device away too long, many files deleted at once and a server running out of space ([Webhook](#webhook)) |
| `--webhook-away-hours` (`STELLWERK_WEBHOOK_AWAY_HOURS`) | `72` | how long a device may be offline before the webhook reports it |
| `--version`, `--help` | | |

`set-password` stores the password's argon2id hash and logs out every session. At a terminal it
asks twice and doesn't show what you type; otherwise it reads one line from standard input, e.g.
`stellwerk set-password <<< 'a long password'`.

`backup` creates the directory, copies the database and the hub's `cert.pem` and `key.pem` into it and
lets only its owner read them. It works while the server runs, and refuses a directory that exists.
The files of the folders and the hub's index are not in it
([Backup and restore](installation.md#sichern-und-wiederherstellen)).

### Webhook { #webhook }

With `--webhook-url` the server sends a small JSON by `POST` when something needs attention, so
ntfy, Gotify, Matrix or a script that writes a mail can tell you without opening the UI:

```json
{
  "event": "conflict",
  "at": 1797845400,
  "device": "laptop",
  "folder": "Documents",
  "text": "notes/plan.txt",
  "lastSeen": null,
  "message": "Conflict in Documents: notes/plan.txt"
}
```

| `event` | When | `text` |
|---|---|---|
| `conflict` | a new conflict on the hub, once per conflict copy, also across restarts; more than five in a folder at once are one notice | the path of the original in the folder, or how many |
| `error` | a device could not apply part of the configuration; an error that stays is sent once, and again only after it was gone. At most 20 per device one by one, then one notice with the number of the others. `folder` is set when the error is about one. Also a folder that Syncthing stopped on a device or on the server (then `device` is `null`), for example because a drive is not mounted: after one to two minutes, once until it runs again, and again after the server restarts; more than five on one device are one notice | what Syncthing or the system said |
| `away` | a device has been offline for `--webhook-away-hours`; once per absence, and again after the server restarts, five minutes after the start at the earliest | empty; `lastSeen` is when it was last connected |
| `deleted` | a device deleted at least 100 files in a folder within 30 seconds, and either 100 more than it changed or over twice as many (so a renamed directory is none); the server still has them as versions, unless versions are off for the folder, which `message` says | how many |
| `space` | the server's disk is nearly full: less than a tenth free, on a large disk less than 20 GB; once until there is enough again, and again after the server restarts | how much is left |

`at` and `lastSeen` are Unix seconds; `device` and `folder` are names, or `null` where none
applies; `message` is one English sentence to show as it is. The body holds names, never file
contents. Each notice is sent once, in the background, with a 10 s timeout: a receiver that is
down or slow holds nothing up, and the failure goes to the log (without the address, which may
carry a token). A receiver that redirects with 307 or 308 gets the notice at the new address; any
other redirect would drop its contents, so it counts as a failure. What was reported once is remembered in the database, so a restart repeats neither a conflict nor an error; only a device that is still away, a folder that is still stopped and a disk that is still nearly full are reported again.

### Server data directory { #datenverzeichnis-der-zentrale }

| Path | Contents |
|---|---|
| `stellwerk.db` | SQLite database: admin, sessions, devices, folders, shares, pairing codes, activity; while the server runs also `stellwerk.db-wal` and `stellwerk.db-shm` |
| `stellwerk.db.schema-<number>` | the database as it was before an update migrated it from this schema ([Going back](installation.md#going-back)) |
| `hub/` | home of the hub Syncthing: `cert.pem`/`key.pem` (its identity), `config.xml`, index database, `stellwerk-syncthing.log` |
| `folders/<Syncthing folder ID>/` | the hub's copy of every folder; old versions in `.stversions/` inside it |
| `syncthing-bin/` | the downloaded and verified Syncthing release |

## Agent { #agent }

```text
stellwerk-agent join [--server URL] [--ca-sha256 FINGERPRINT] [CODE]
                                             pair this device
stellwerk-agent run [--name NAME] [--syncthing PATH]
                                             run in the foreground
stellwerk-agent status [--json]              how the running agent is doing
stellwerk-agent service install              run in the background from login on
stellwerk-agent service uninstall            stop and remove the background service
stellwerk-agent licenses                     the third-party libraries in it and their licenses
```

| Option | Applies to | What it does |
|---|---|---|
| `--data-dir` (`STELLWERK_AGENT_DATA`) | all | where the agent keeps its key, its Syncthing and that Syncthing's database |
| `--server URL` | `join` | the server, `https://…` or `http://…`; if omitted, found via mDNS |
| `CODE` | `join` | the one-time code from **Pair device**; without it the device waits for approval |
| `--ca-sha256 FINGERPRINT` | `join` | the server is behind a private CA with this SHA-256 fingerprint: fetch the CA from `/ca.crt`, keep it if the fingerprint matches, and trust it for the server from then on |
| `--name NAME` | `run` | the device name suggested to the server when pairing; the hostname by default. Only for `run` in the foreground: the service always suggests the hostname. You rename the device later in the UI |
| `--syncthing PATH` (`STELLWERK_SYNCTHING`) | `run` | use this Syncthing binary instead of downloading the pinned one |
| `STELLWERK_TRAY` | `run` | `0` leaves out the [tray icon](user-guide.md#tray-icon) on Linux |
| `--json` | `status` | print the status as JSON, for scripts and assistants |

`join` creates the device's Ed25519 key, stores it with the server and code in `agent.json` and
shows the key's fingerprint; with `--ca-sha256` it also stores the server's CA there. Running `join`
again replaces the server and code but keeps the key (and the CA, for the same server); with a new
code, a device that was paired before comes back as the same device. If `agent.json` exists but
cannot be read, `join` stops instead of creating a new key; delete the file to pair the device as a
new one.

`status` shows what the [tray icon](user-guide.md#tray-icon) shows, on every system: whether the
agent is connected, how each folder is doing and what failed. Its exit code says the same in one
number:

| Exit code | Meaning |
|---|---|
| `0` | connected, every folder in sync |
| `1` | a problem: a folder has an error or files that failed to sync, applying the configuration failed, or the server turned the agent away |
| `2` | not done yet: connecting, offline, waiting for approval, or syncing |
| `3` | the agent is not running |

With `--json` it prints the agent's `status.json` with `"running": true`, or `"running": false`
when the agent is not running. `state` is `inSync`, `syncing`, `offline`, `waiting` or `problem`;
`connection.state` is `connecting`, `connected`, `waiting` (with `fingerprint`), `offline` or
`rejected` (with `reason`); every folder has `health` (`inSync`, `syncing`, `behind`, `failed`,
`error`, `unknown`), `needFiles`, `needBytes`, `failedFiles` and, when it stopped, `error`;
`applyErrors` lists what failed when applying the configuration. Use the same `--data-dir` as the
agent.

`service install` sets up the service for the binary it is run from and for the data directory it
is given, and starts it. Run it again after moving the binary, or to restart the agent.

On Windows there is a second program, `stellwerk-agent-background.exe`: the same agent without a
console window, which the task starts at login and whenever it doesn't run. It runs `run` and writes its log to `agent.log`.

### Agent data directory { #agent-data-directory }

By default:

| System | Path |
|---|---|
| Linux | `~/.local/share/stellwerk-agent` |
| macOS | `~/Library/Application Support/stellwerk-agent` |
| Windows | `%LOCALAPPDATA%\stellwerk-agent` |

| Path | Contents |
|---|---|
| `agent.json` | the server's address, the device's secret key and, until pairing, the code; readable only by the user |
| `syncthing/` | home of the agent's Syncthing: identity, configuration, index database; `replaced-ignores/` holds the ignore patterns that folders had before Stellwerk took them over |
| `syncthing-bin/` | the downloaded and verified Syncthing release |
| `agent.log` | the log on macOS and Windows (on Linux it goes to the journal) |
| `status.json` | the running agent's status for `stellwerk-agent status`; rewritten on every change and once a minute, removed when the agent stops |
| `agent.lock` | locked while an agent runs, so that no second one starts with this directory |
| `update.json` | after an update, until the new version has proved itself: the versions and the number of starts |
| `stop` | written by `service uninstall` to ask a running agent to stop; removed by the agent |
| `ignore.d/*.list` | exclusions that other programs on this device write (below) |

The synced folders are not in the data directory but wherever their paths point (by default
`~/Stellwerk/<folder>`).

### Exclusions from other programs { #exclusions-from-other-programs }

A program that transfers some files itself, and where Syncthing must not write them as well, puts a
list in `ignore.d/<program>.list` in the agent's data directory: one absolute path per line, `#`
starts a comment. Paths are taken as they stand, and one with a space at the start or end gets no
pattern, because Syncthing trims pattern lines. Spielstand writes `spielstand.list` with the save
game files it syncs.

The agent adds every listed path that lies in a folder to that folder's ignore patterns, as a
pattern from the folder's root that matches exactly that path (characters that Syncthing's patterns
read specially are escaped, with `\` or `|` on Windows). A path that reaches the folder through a
link counts as inside it. The pattern goes before the first line with `!` or `#include`, because
Syncthing stops at the first matching pattern. The agent applies the lists with every desired state
and rereads them every 10 seconds, so a changed list takes effect without the server, once two
readings in a row are the same; if applying fails, it tries again after a pause that grows up to an
hour. While a list cannot be read, the exclusions stay as they were. If the agent has not read the
lists since it last connected, it changes nothing in Syncthing and shows the reason as an error on
the device. Programs should write a list to another name and rename it, so that the agent never sees
half of it. The lists stay on the device: the
patterns from the server are unchanged, and every other device gets the same exclusions from its
own list.

## Logs { #logs }

Both programs log to standard error, at level `info` by default. `RUST_LOG` changes that, e.g.
`RUST_LOG=debug` or `RUST_LOG=stellwerk_engine=debug,info`. The Syncthing instances log to
`stellwerk-syncthing.log` in their home directory. The log starts over at every start and at 10 MB;
the previous one stays as `stellwerk-syncthing.log.1`. The agent warns once about a connection
problem; while the same problem repeats, it logs each further attempt only at level `debug`, so
`agent.log` doesn't grow while the server cannot be reached.

## Ports { #ports }

| Port | Where | What |
|---|---|---|
| 8080/tcp | server | web UI, REST API (`/api/…`), UI WebSocket (`/api/ws`), agents' WebSocket (`/api/agent/ws`) |
| 22001/tcp | server | sync port of the hub Syncthing |
| 5353/udp | server, agent during `join` | mDNS: `_stellwerk._tcp` |
| random, 127.0.0.1 | server and devices | each Syncthing's GUI/REST API, with a new API key at every start; reachable only locally |
| random, all interfaces | devices | the listen port of the agent's Syncthing; never dialed, since the devices dial the hub |

## Times and limits { #zeiten-und-grenzen }

| What | Value |
|---|---|
| pairing code | valid for 15 minutes, works once; only its hash is stored, and deleted with a new code a day later |
| API token | until revoked or until a new admin password is set; only its hash is stored |
| login session | 30 days; logins are checked one after another, and a failed login waits half a second, twice as long with each further failure in a row, up to 8 s |
| waiting devices (LAN pairing) | at most 20, in memory, gone when the agent disconnects or the server restarts |
| agents' WebSocket | connections before the sign-in, message size and the fields of the hello are limited ([Security](security.md#grenzen-am-websocket)) |
| agent reconnect | after 1 s, doubling up to 30 s, from 1 s again once the server has let the agent in; 60 s after being turned away |
| agent heartbeat | agent and server each ping every 30 s; a connection silent for 90 s counts as lost, also while connecting |
| retry on a device | a desired state that could not be fully applied is tried again after 10 s, doubling up to 1 hour; reported again only when its errors change |
| start of Syncthing | up to 30 minutes until its API answers, noted in the log every minute; a Syncthing that exits fails at once |
| download of Syncthing | fails after 30 s without a connection or 60 s without data; no limit for the whole download |
| agent update | 170 s per file |
| hub resync | after an error 1 s, doubling up to 60 s, until it works or the revision changes |
| live status from a device | on change, at most about once a second |
| activity “changed N files”, “deleted N files” | counted per device and folder over 30 seconds |
| reading in changed files | after 2 seconds; a file that keeps changing, and deletions while other files change, after 60 seconds at the latest |
| stopped folders | checked every minute, reported when two checks in a row find one |
| conflict scan on the hub | 30 seconds after the last one, after a long scan 20 times as long as it took, at most 10 minutes; at once after resolving a conflict |
| last seen | noted every minute for every device that is online |
| webhook | a device away is checked every minute, first 5 minutes after the start; each notice gets 10 s |
| conflict and version diff | UTF-8 text files up to 256 KB and 2,000 lines |
| versions on the hub | staggered, 365 days for a new folder; per folder off, 30 or 90 days, 1 or 3 years ([Settings](user-guide.md#settings-rename-ignore-patterns-remove)) |
| folder name | at most 100 characters, each name once, ignoring case |
| free space on the server | checked every minute; low below a tenth of the disk, at most 20 GB |
| default path of a new share | `~/Stellwerk/<folder name>`; characters and names Windows refuses are replaced |
| search on a device | 8 levels deep, 50 hits, 10 s on the device; the server waits 15 s |
| folder picker response | the server waits 5 s |
| files not in sync | up to 5,000 files per device and folder on the page, 1,000 from the API without `limit`; at most 500 looked up one by one on the device; the server waits 30 s for the device, 60 s for a revert to start |

## REST API { #rest-api }

The web UI uses the API under `/api`; it is not a stable public interface yet. Every request except
`/api/session`, `/api/login` and `/api/health` needs the session cookie, and every change also needs the
`X-CSRF-Token` header with the token from the login. Scripts use an [API token](user-guide.md#api-tokens)
instead: `Authorization: Bearer stw_…`, no CSRF token. The endpoints, and which of them a token may
call, are listed in [Architecture](architecture.md#login-and-api). AI assistants use the
[MCP server](user-guide.md#claude-code-and-other-assistants-mcp) at `/mcp` with the same tokens.
