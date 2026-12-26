# Security

What protects what in Stellwerk, and whom you have to trust. In short: **Whoever controls the
server decides which folders every device syncs, and where.** Protect the admin password and the
server the way you would protect the devices themselves.

## Trust model { #vertrauensmodell }

| Party | Can |
|---|---|
| **Admin** (the one login) | decide for every device which folders it syncs, in which mode and under which local path; read every file on the server and download its versions (always as an attachment, never shown by the browser itself, and never through a symbolic link a device synced); resolve conflicts and restore versions |
| **Server** (root on the host, or the container's volume) | read and change every synced file in the hub's copy, the database and the hub's identity |
| **A paired device** | send its changes into the folders it holds in mode Both or Send only; they reach the server and every other device of those folders |
| **Someone on the LAN** | ask to be paired without a code; only becomes a device once the admin approves it |
| **Someone on the internet** | reach the login page, the agents' sign-in and `/api/health` (only `200` or `503`), if the web port is public |

**The agent follows the server.** It sets up its Syncthing the way the desired state says,
including a folder's local path, with the rights of the user it runs as. It doesn't restrict
paths. So an admin, or an attacker with the admin password or control over the server, can share
a folder with any path the device's user can read or write, and so read files from the device or
put files on it. That is the point of central management, and also why the Stellwerk server is
the most valuable part to protect. The agent never deletes files, and it never runs commands it
receives.

**The server holds plaintext.** The hub holds a normal, unencrypted copy of every folder, with
versions. Encrypting folders on the hub (Syncthing's untrusted devices) is not supported yet.

## Connections { #verbindungen }

```text
Browser ──HTTPS (proxy)──▶ Server ◀──WSS (proxy)── Agent
                             │                        │
                     REST, 127.0.0.1           REST, 127.0.0.1
                             ▼                        ▼
                     Hub Syncthing ◀──TLS 1.3──▶ Device Syncthing
```

- **Browser and agents → server.** One web port for the UI, the API and the agents' WebSocket.
  Stellwerk itself speaks plain HTTP; TLS comes from the reverse proxy
  ([Installation](installation.md#reverse-proxy-and-tls)). The agents check the proxy's
  certificate against the system's root certificates, plus a private CA if the server has one
  (`--ca-cert`): the agent fetched it during pairing without trusting the connection, and kept it
  only because its SHA-256 matched the fingerprint in the pairing command, which the admin copied
  from the UI over a connection they already trust. `/ca.crt` needs no login and serves only the
  first certificate in the file. Versions up to 0.5.0 served the whole file: if yours also held the
  CA's private key, replace that key. A server address with `http://` is fine on a
  trusted LAN, but then nothing is encrypted, not even the pairing code.
- **Devices ↔ hub.** Syncthing's own protocol: TLS with each side's certificate, and each side
  accepts only the device IDs (hashes of the certificates) it was given. The server gives every
  agent the hub's ID and gives the hub the IDs of all approved devices, so no one else can join a
  folder, not even through the open sync port. Discovery servers and relays are off; data only
  goes between a device and the hub.
- **Stellwerk → Syncthing.** Each Syncthing's GUI/REST API listens on `127.0.0.1` on a random
  port, with a new random API key on every start. The key reaches Syncthing through the
  environment, not the command line, where any local user could read it (`ps`). Other users on
  the machine could reach the port, but not without the key.

## The data directory { #data-directory }

- A data directory the server creates is readable only by its user (`700`), and so is a new
  `folders/` inside it. The database `stellwerk.db`, with the password hash and the activity log,
  gets `600` on every start, in older installations too.
- A directory that already exists keeps its mode, so other programs on the server that read the
  hub's copies in `folders/` keep working. If nothing else needs them, close an older one yourself:
  `chmod 700 /srv/stellwerk`.
- To let another program read the copies in a new installation, open the data directory and
  `folders/` to it (`chmod 755` on both, or a common group), and leave `UMask=0077` out of the
  [systemd unit](installation.md#zentrale-als-programmdatei): otherwise the directory of each new
  folder is closed to everyone but the server's user. The database stays closed either way.

## Admin login { #admin-anmeldung }

- One admin, with a password stored as an **argon2id** hash. It is only set on the server
  (`stellwerk set-password`), never over the web.
- A login creates a random session token. The browser gets it in a cookie that is `HttpOnly`,
  `SameSite=Strict` and, behind HTTPS (`X-Forwarded-Proto: https`), `Secure`. Behind several
  proxies that pass on a list, the first entry counts, for `X-Forwarded-Host` too. The database stores
  only the token's hash. Sessions are valid for 30 days; a new password ends all of them.
- Every change needs the `X-CSRF-Token` header with a second token from the login, so another
  website can't make your browser change anything.
- Passwords are checked one after another. A wrong one is only answered after a delay: half a
  second, twice as long with each further failure in a row, up to 8 seconds. These delays run one
  after another too, so wrong guesses sent in parallel are answered no faster than in series. The
  right password waits only for the checks ahead of it, not for the delays of others. Many guesses
  at once can still hold up your login, because each one that arrived earlier is checked first, and
  a typo of your own waits behind the delays of others: reload the page and try again.
- The delays don't limit someone who sends the next guess without waiting for the answer; only the
  checks one after another do. There is no lockout; use a long password, and if the login is
  public, consider restricting it in the proxy (e.g. only from your VPN).
- Stellwerk doesn't slow down each sender separately. Behind the proxy, every request comes from
  the proxy's address. Stellwerk only learns the sender's address if the proxy passes it on in
  `X-Forwarded-For`, and unless the proxy overwrites that header, a guesser can put a new address
  in it every time. So Stellwerk would need a setting for which proxy to trust. The proxy knows
  the real address, so a limit per sender belongs there.
- The UI's live WebSocket (`/api/ws`) checks the session before every update and closes as soon
  as the session is gone (sign-out, expiry, new password). It refuses (`403`) a page whose
  `Origin` names a different host, even another subdomain of the same domain, where the browser
  still sends the `SameSite=Strict` cookie; behind a proxy, `X-Forwarded-Host` counts as the own
  host, and where the proxy sends `X-Forwarded-Proto`, a page over another scheme (`http` next to
  `https`) is refused too; `wss` and `ws`, which Traefik sends for a WebSocket, count as `https`
  and `http`.
- Behind a TLS proxy, the cookie only gets `Secure` if the proxy sets
  `X-Forwarded-Proto: https` (the examples in
  [Installation](installation.md#reverse-proxy-and-tls) do).
- Every answer carries security headers, with or without a proxy: a `Content-Security-Policy`
  that allows scripts only from the server itself and no framing by other pages
  (`frame-ancestors 'none'`, plus `X-Frame-Options: DENY` for older browsers), and
  `X-Content-Type-Options: nosniff` and `Referrer-Policy: no-referrer`. HSTS is up to the proxy
  that terminates TLS.

## API tokens { #api-tokens }

- For scripts and AI assistants, the admin creates API tokens in the web UI
  (**API tokens**). A token consists of 32 random bytes with the prefix `stw_`; the database
  stores only its SHA-256, and the UI shows it once.
- A token is sent as `Authorization: Bearer …`. The browser never sends it on its own, so it
  needs no CSRF token.
- Its scope limits it: **Read** sees the overview, the status, the activity, the leftovers on the
  server and the folders on the devices; **Manage** also creates and renames folders, sets ignore
  patterns and applies shares. Removing or blocking devices, pairing, deleting folders or
  leftovers, conflicts, versions (restoring them and how long the hub keeps them, since shorter
  deletes old ones and off keeps no new ones) and the tokens themselves are denied to every token (`403`), so a leaked
  token can't let a device in, throw one out or thin out the history.
- A token with **Manage** can still share a folder with any paired device, under any path there:
  treat it like the admin password. Use **Read** where that is enough, give every script and every
  assistant its own token, and revoke the ones you no longer need (the list shows when each was
  last used).
- A new ignore pattern can't name a file outside the folder (`#include ../…`), with a token or in
  the browser; one that is already set stays. This doesn't cover what an included file inside the
  folder leads to: a symbolic link or another `#include` can still make Syncthing read a file
  elsewhere. Stellwerk therefore leaves lines from included files out of the errors it shows; only a
  pattern set in Stellwerk itself is quoted.
- Every change a token makes to folders and shares is in the activity log with the token's name, so
  give each one a name that says where it is used. Tokens with **Read** see these names too.
- A new admin password revokes every token, because whoever knew the old one could have created
  one.
- The MCP server at `/mcp` accepts only API tokens, never the session cookie, and offers a token
  only the tools of its scope. It rejects requests whose `Origin` names a different host, so a web
  page can't reach it through your browser. An assistant with a token with **Manage** can set up
  any share a person could set up in the matrix; Claude Code asks before every tool that changes
  something, so leave that prompt on for `apply_shares`.

## Pairing and device sign-in { #koppeln-und-anmeldung-der-gerate }

- **One-time code.** Random, valid for 15 minutes, usable once; the database stores only its
  hash. It proves to the server that the person running `join` was allowed to pair.
- **Device key.** `join` creates an **Ed25519** key pair on the device; the private key stays in
  `agent.json`, readable only by the user (on Linux and macOS with file mode `600`). On every
  connection the server sends a new random nonce, and the agent signs it together with everything
  else its hello says (code, Syncthing device ID, name, operating system, versions). So a recorded
  sign-in can't be replayed, and someone who can read and change an `http://` connection can
  neither keep the signature and insert their own Syncthing ID nor take the code into a hello of
  their own. They can still read the code; use HTTPS wherever the network isn't trusted. After the
  first sign-in the code drops away; the key alone identifies the device. Every device must have
  its own Syncthing device ID: a device that reports an ID belonging to another device (a copied
  Syncthing home) is rejected, and so is one whose ID isn't valid. Its check digits are checked on
  every sign-in, because the hub's Syncthing refuses a whole folder if one of its devices has an
  invalid ID. If an older version stored one, the server leaves out only that device and says so in
  the activity log.
- **Pairing on the LAN without a code.** A device that arrives without a code only waits. The UI
  shows its key's **fingerprint** (the first 8 bytes of the SHA-256 of the key, e.g.
  `3F2A-91BC-04DE-77A1`), and `join` shows the same one on the device. Approve it only if both
  match; otherwise someone else on the network could pose as your device.
  `--lan-pairing false` turns this off.
- **Blocking and removing.** A blocked device is rejected at sign-in, gets no desired state, and
  the hub drops it as a peer, so it can no longer sync. Removing deletes it; its key is then
  unknown, and it would have to be paired again.

### Limits on the agents' WebSocket { #grenzen-am-websocket }

Anyone who reaches the web port can open `/api/agent/ws`, so what arrives there is limited:

| What | Limit | Beyond it |
|---|---|---|
| connections without a valid, signed hello | 128 at once | the oldest is closed, so connections that just stay open don't keep a paired device out |
| time to send that hello | 30 seconds | the connection is rejected |
| one message | 16 MiB | the session ends |
| device name in the hello | 255 bytes | the hello is rejected, and the device doesn't show up as waiting |
| operating system | 32 bytes | same |
| agent and Syncthing version | 64 bytes each | same |
| Syncthing device ID | 63 bytes | same |

There is no rate limit per address. Whoever opens about 128 new connections within one round trip of
a device (2,500 per second at 50 ms, 640 at 200 ms) can still push it out while it signs in, and a
single computer can do that. 128 connections that each send most of a large message can also tie up
several GiB of memory, for 30 seconds each and for as long as someone keeps opening new ones. Behind
a reverse proxy the server only sees the proxy's address: set a limit there if the port is public.

## On the devices { #auf-den-geraten }

- The agent runs as a normal user, without administrator rights, so it can only reach what that
  user can reach.
- It downloads exactly the Syncthing version pinned in the source code from Syncthing's GitHub
  releases and checks its **SHA-256** against the checksum compiled into Stellwerk before
  starting it. Syncthing's own auto-upgrade is off.
- It never touches another Syncthing on the same machine; its own runs with its own home
  directory and its own ports.
- At the server's request it lists the subdirectories of a directory (the folder picker) or
  searches for directories by name. Only names and paths of directories leave the device, never
  files or their contents; a search skips hidden directories, follows no symbolic links and stops
  after 8 levels, 50 matches or 10 seconds.

## Updates and releases { #updates-und-releases }

GitHub Actions builds release images and agents from the tagged source code, after the full test
suite. Every release lists the agents' SHA-256 sums in `SHA256SUMS`.

An agent only updates itself when the UI asks it to. The server only names a version: the agent
downloads it over HTTPS from the fixed address of the project's GitHub releases, checks it
against `SHA256SUMS` and only installs a newer `x.y.z`. So a compromised server can ask for a
genuine newer release, but can't put a program of its own on the devices or roll back to an
older one. There is no signature on top: whoever controls the project's GitHub releases could
publish a malicious version, and the agents would trust it.

## Checklist { #checkliste }

- [ ] The web port is reachable from outside only over HTTPS.
- [ ] The admin password is long and isn't used anywhere else.
- [ ] Only the API tokens in use exist, each with the narrowest scope that is enough.
- [ ] `stellwerk backup` runs regularly ([Backup](installation.md#sichern-und-wiederherstellen)), and
      the backup, which holds the hub's private key, is protected as well as the server.
- [ ] Waiting devices are approved only after comparing the fingerprint.
- [ ] A lost or sold device is **blocked** or **removed** in the UI.

## Reporting a vulnerability { #eine-schwachstelle-melden }

How to report one privately and which versions get fixes is in
[`SECURITY.md`](https://github.com/Speicherstadt/stellwerk/blob/main/SECURITY.md).
