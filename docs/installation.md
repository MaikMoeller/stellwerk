# Installation

Stellwerk has two parts to install: the **server** once on a machine and the **agent** on every
device. This page covers both for real-world use: TLS, firewall, backups, updates. For a quick first
try, [Getting started](getting-started.md) is shorter.

No server or IT of your own? Stellwerk is available hosted on request or through an IT service
provider, see [Hosted or through a partner](hosted.md).

Every [release](https://github.com/Speicherstadt/stellwerk/releases) publishes the image
`tristanteu/stellwerk` on Docker Hub and `ghcr.io/speicherstadt/stellwerk` and includes the
agents. Releases from before the move to the Speicherstadt organization stay under
`ghcr.io/firsttris/stellwerk`, which gets no new versions; switch to Docker Hub or to the new
name. How to build them yourself is under [Development](development.md#building).

## Requirements { #voraussetzungen }

**Server**

- Linux on `amd64` or `arm64`, with Docker or Podman, or the single binary.
- Space for a complete copy of every folder including versions: by default the hub keeps old
  versions of changed and deleted files for one year.
- Reachable from the devices on two ports:

| Port | Protocol | Used by | Must be reachable |
|---|---|---|---|
| 8080 (default for `--listen`) | HTTP, WebSocket | web UI, agents' connection to the server | from the devices and your browser; from outside only through a TLS proxy (443) |
| 22001 (default for `--hub-listen`) | TCP (Syncthing, TLS) | file transfer between the devices and the hub | from the devices, directly |
| 5353 | UDP multicast (mDNS) | pairing on the LAN without a code | only on the LAN; optional |

The hub uses 22001 rather than the usual Syncthing port 22000, so a Syncthing that already runs on
the server keeps its port.

**Devices**

- Linux (`x86_64`, `aarch64`; static builds that run on any distribution), Windows 10
  or 11 (`x86_64`), macOS (Apple Silicon and Intel).
- Outgoing connections to the server on the two ports above. The devices need **no** open port;
  the hub never dials them.
- No administrator rights: the agent runs as a normal user.

## Server as a container { #zentrale-als-container }

The image contains the server with the web UI and the pinned Syncthing. It runs as an unprivileged
user (UID 65532), keeps everything under `/data` and shuts down cleanly on `SIGTERM`, along with
the hub Syncthing.

### Docker Compose { #docker-compose }

```yaml
services:
  stellwerk:
    image: tristanteu/stellwerk:latest
    restart: unless-stopped
    stop_grace_period: 30s      # time to close the database and the hub cleanly
    ports:
      - "127.0.0.1:8080:8080"   # web UI and agents, only for the TLS proxy on this host
      - "22001:22001"           # the hub's sync port, reachable from the devices
    environment:
      STELLWERK_HUB_ADDRESS: tcp://sync.example.org:22001
      STELLWERK_PUBLIC_URL: https://sync.example.org
    volumes:
      - stellwerk:/data
volumes:
  stellwerk:
```

```bash
docker compose up -d
docker compose exec stellwerk stellwerk set-password
```

At a terminal it asks twice and doesn't show what you type. From a script, pipe the password in
instead: `docker compose exec -T stellwerk stellwerk set-password <<< 'a long password'`.

`STELLWERK_HUB_ADDRESS` tells the devices where to reach the hub. In a container the hostname is
the container's, so always set the address. If you map the hub to a different port on the
outside, that port goes in the address.

If you use a host directory instead of the volume, it must belong to the container's user:
`sudo chown 65532:65532 /srv/stellwerk`.

### Podman Quadlet { #podman-quadlet }

`/etc/containers/systemd/stellwerk.container`:

```ini
[Unit]
Description=Stellwerk server

[Container]
Image=docker.io/tristanteu/stellwerk:latest
PublishPort=127.0.0.1:8080:8080
PublishPort=22001:22001
Environment=STELLWERK_HUB_ADDRESS=tcp://sync.example.org:22001
Environment=STELLWERK_PUBLIC_URL=https://sync.example.org
Volume=stellwerk.volume:/data
AutoUpdate=registry
StopTimeout=30
HealthCmd=["/usr/local/bin/stellwerk", "healthcheck"]
HealthStartPeriod=31m

[Service]
Restart=always

[Install]
WantedBy=multi-user.target
```

`/etc/containers/systemd/stellwerk.volume` contains only `[Volume]`. Then:

```bash
systemctl daemon-reload && systemctl start stellwerk
podman exec -it systemd-stellwerk stellwerk set-password
```

`AutoUpdate=registry` lets `podman auto-update` (or its timer) pull new images.

### Pairing on the LAN from a container { #lan-pairing-from-a-container }

mDNS needs the server on the same network segment as the devices. With port mapping the
announcement doesn't leave the container; use the host network for it (`network_mode: host` in
Compose, `Network=host` in Quadlet, and leave out the port mappings). Without that, pass
`--server` to `stellwerk-agent join`; approving a device without a code works the same way.

## Server as a binary { #zentrale-als-programmdatei }

The server is one file, `stellwerk`, with the UI built in. On first start it downloads the pinned
Syncthing into its data directory, or uses one you give it with `--syncthing`.

```bash
stellwerk --data-dir /srv/stellwerk set-password      # once; asks for the password
stellwerk --data-dir /srv/stellwerk \
  --listen 127.0.0.1:8080 \
  --hub-listen tcp://0.0.0.0:22001 \
  --hub-address tcp://sync.example.org:22001 \
  --public-url https://sync.example.org
```

As a systemd service it gets its own user, which must own the data directory. So create the user first
and set the password as that user (as root):

```bash
useradd --system --home /srv/stellwerk --create-home stellwerk
sudo -u stellwerk stellwerk --data-dir /srv/stellwerk set-password
```

`/etc/systemd/system/stellwerk.service`:

```ini
[Unit]
Description=Stellwerk server
After=network-online.target
Wants=network-online.target

[Service]
User=stellwerk
Environment=STELLWERK_DATA=/srv/stellwerk
Environment=STELLWERK_LISTEN=127.0.0.1:8080
Environment=STELLWERK_HUB_ADDRESS=tcp://sync.example.org:22001
Environment=STELLWERK_PUBLIC_URL=https://sync.example.org
ExecStart=/usr/local/bin/stellwerk
UMask=0077
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
systemctl enable --now stellwerk
```

Every option is in the [Reference](reference.md#zentrale).

### Health check { #health-check }

`GET /api/health` answers `200` when the database and the hub Syncthing respond, otherwise
`503`; it needs no login and says nothing else. The image runs `stellwerk healthcheck`, which asks
the server at `--listen`, as its `HEALTHCHECK`, so `docker ps` shows it as `healthy`. For the first
31 minutes a server that doesn't answer yet counts as `starting`, not `unhealthy`: after an update
the hub Syncthing may first migrate its database, for up to 30 minutes. This delays nothing: with
its first answer the server counts as `healthy`. Point external monitoring at the same address.

## Reverse proxy and TLS { #reverse-proxy-and-tls }

The admin password, the session cookie and the devices' sign-in all go over the web port. Put it
behind a reverse proxy with HTTPS before it is reachable from outside your own network. The proxy
must:

- pass through WebSockets on `/api/ws` (the UI's live updates) and `/api/agent/ws` (the
  agents);
- set `X-Forwarded-Proto: https` so the server marks the session cookie as `Secure`.

The hub port 22001 does **not** go through the proxy: Syncthing encrypts it itself with TLS and
fixed device IDs.

=== "Caddy"

    ```caddy
    sync.example.org {
        reverse_proxy 127.0.0.1:8080
    }
    ```

    Caddy gets the certificate, passes WebSockets through and sets `X-Forwarded-Proto` on its own.

=== "nginx"

    ```nginx
    server {
        listen 443 ssl;
        server_name sync.example.org;
        # ssl_certificate …; ssl_certificate_key …;

        location / {
            proxy_pass http://127.0.0.1:8080;
            proxy_http_version 1.1;
            proxy_set_header Upgrade $http_upgrade;
            proxy_set_header Connection $connection_upgrade;
            proxy_set_header Host $host;
            proxy_set_header X-Forwarded-Proto $scheme;
            proxy_read_timeout 1h;   # the WebSockets stay open
        }
    }
    map $http_upgrade $connection_upgrade { default upgrade; '' close; }
    ```

=== "Traefik (Compose labels)"

    ```yaml
        labels:
          - traefik.enable=true
          - traefik.http.routers.stellwerk.rule=Host(`sync.example.org`)
          - traefik.http.routers.stellwerk.entrypoints=websecure
          - traefik.http.routers.stellwerk.tls.certresolver=letsencrypt
          - traefik.http.services.stellwerk.loadbalancer.server.port=8080
    ```

    Traefik passes WebSockets through and sets `X-Forwarded-Proto` on its own. Leave out the
    port mapping for `8080` in that case.

Once the proxy is up, you pair devices with `--server https://sync.example.org`. The pairing
dialog takes the address from the browser, so open the UI through the proxy. A certificate from
a private CA needs `--ca-cert`, see [Behind a private CA](#behind-a-private-ca).

## Firewall { #firewall }

Open on the server:

- **443/tcp** to the proxy (or 8080/tcp if you stay on the LAN without a proxy);
- **22001/tcp** to the hub;
- **5353/udp** only on the LAN, if you want to pair without a code.

Syncthing's local discovery, global discovery and relays are off on the hub and on every agent:
the devices connect directly to the hub address, to nothing else.

## Agent on a device { #agent-on-a-device }

**Pair device** in the UI shows a command with a fresh code and the server's version in place of
`X.Y.Z`; run it on the device in a terminal as a normal user:

=== "Linux, macOS"

    ```bash
    curl -fsSL https://github.com/Speicherstadt/stellwerk/releases/download/vX.Y.Z/install.sh | sh -s -- https://sync.example.org K7Q2-MX9P-41TZ
    ```

=== "Windows (PowerShell)"

    ```powershell
    & ([scriptblock]::Create((irm https://github.com/Speicherstadt/stellwerk/releases/download/vX.Y.Z/install.ps1))) https://sync.example.org K7Q2-MX9P-41TZ
    ```

The script (`installer/install.sh`, `install.ps1`) is attached to every release; the dialog uses
the one for the server's own version. It downloads the agent of that version from the release,
checks it against the release's `SHA256SUMS`, pairs it and installs the service: on Linux and
macOS the binary goes to `~/.local/bin/stellwerk-agent`, on Windows the
[installer](#windows-installer) runs without prompts. Without the code, the device waits for
approval in the UI. If you run the command again on a paired device, the agent is updated and
the pairing stays. The device must reach `github.com`; without that, install by hand as below.

### Behind a private CA { #behind-a-private-ca }

If the reverse proxy's certificate comes from a private CA, for example from Caddy's
`tls internal` or from step-ca, no device trusts it yet: `curl` and the agent refuse the
connection. Give the server the CA's certificate with `--ca-cert` (`STELLWERK_CA_CERT`). It
serves the CA at `/ca.crt`, and the pairing dialog adds the CA's SHA-256 fingerprint to the
command (`--ca-sha256 …`, on Windows `-CaSha256 …`). The agent fetches the CA from the server,
keeps it only if the fingerprint matches, and trusts it from then on, alongside the system's root
certificates; nothing has to be installed by hand on the device. The fingerprint comes from the
UI, which you opened over a connection you already trust, so a machine in between can't slip in
its own CA.

With Caddy in Docker Compose, you give Stellwerk Caddy's root certificate:

```yaml
services:
  stellwerk:
    # …
    environment:
      STELLWERK_CA_CERT: /caddy/pki/authorities/local/root.crt
    volumes:
      - stellwerk:/data
      - caddy_data:/caddy:ro    # the volume where Caddy keeps /data
```

`openssl x509 -in root.crt -noout -fingerprint -sha256` shows the same fingerprint as the
dialog, without the colons.

### By hand { #by-hand }

Download the agent for the device from the release, or build it. Put it where it can stay: the
service starts it from that location.

=== "Linux"

    ```bash
    mkdir -p ~/.local/bin
    install -m 755 stellwerk-agent-linux-x86_64 ~/.local/bin/stellwerk-agent
    stellwerk-agent join --server https://sync.example.org K7Q2-MX9P-41TZ
    stellwerk-agent service install
    ```

    A user service stops when the user logs out. To keep the agent running without a login (a
    server, a PC without a screen), allow lingering once:
    `loginctl enable-linger $USER` (with `sudo` on some distributions).

=== "macOS"

    ```bash
    mkdir -p ~/.local/bin
    install -m 755 stellwerk-agent-macos-aarch64 ~/.local/bin/stellwerk-agent
    xattr -d com.apple.quarantine ~/.local/bin/stellwerk-agent 2>/dev/null
    ~/.local/bin/stellwerk-agent join --server https://sync.example.org K7Q2-MX9P-41TZ
    ~/.local/bin/stellwerk-agent service install
    ```

    The binary isn't notarized yet; once you remove the quarantine flag, macOS starts it. Use
    `-macos-x86_64` on an Intel Mac.

=== "Windows (zip)"

    Extract `stellwerk-agent-windows-x86_64.zip` to `%LOCALAPPDATA%\Programs\Stellwerk`; it
    contains `stellwerk-agent.exe` and `stellwerk-agent-background.exe`. In PowerShell in that
    folder:

    ```powershell
    .\stellwerk-agent.exe join --server https://sync.example.org K7Q2-MX9P-41TZ
    .\stellwerk-agent.exe service install
    ```

### Windows installer { #windows-installer }

`stellwerk-agent-setup-windows-x86_64.exe` does all of that in one go, for the current user and
without administrator rights: it installs both programs to `%LOCALAPPDATA%\Programs\Stellwerk`,
asks for the server's address and the code (empty for pairing on the LAN), pairs the device and
sets up the task. If pairing fails, an agent that is already installed keeps running unchanged.
**Settings → Apps → Stellwerk Agent → Uninstall** stops and removes it; the
data directory stays, so the pairing is kept when you install again.

Without prompts, e.g. for a deployment script:

```powershell
stellwerk-agent-setup-windows-x86_64.exe /S /SERVER=https://sync.example.org /CODE=K7Q2-MX9P-41TZ
```

The installer isn't code-signed yet, so SmartScreen may warn on first start
(**More info → Run anyway**).

### Running in the background { #running-in-the-background }

`stellwerk-agent service install` starts the agent now and at every login, as the current user.
`service uninstall` stops the agent and its Syncthing and removes the service; the data directory
stays. `stellwerk-agent run` runs it in the foreground instead, e.g. to follow its log.

| System | Service | Log |
|---|---|---|
| Linux | systemd user unit `~/.config/systemd/user/stellwerk-agent.service` | `journalctl --user -u stellwerk-agent` |
| macOS | launchd agent `~/Library/LaunchAgents/io.github.firsttris.stellwerk.agent.plist` | `agent.log` in the data directory |
| Windows | task `Stellwerk\Agent` in Task Scheduler at login, starts `stellwerk-agent-background.exe` (without a window) | `agent.log` in the data directory |

On Windows the task also tries every minute to start the agent, which does nothing while it runs. So
an agent you end in Task Manager or Task Scheduler comes back; to keep it off, disable the task or run
`service uninstall`.

The service remembers the binary path and the data directory it was installed with. If you moved
the binary, run `service install` again from the new location.

### Removing the agent from a device { #den-agenten-von-einem-gerat-entfernen }

1. `stellwerk-agent service uninstall` (or uninstall the Windows app).
2. Delete the binary and, to forget the pairing, the data directory
   ([where it is](reference.md#agent-data-directory)).
3. In the UI, **Devices → Remove …**. The synced folders stay on the device as normal
   files.

## Updating { #updating }

**Server.** Make a [backup](#sichern-und-wiederherstellen), then pull the new image and recreate the
container (`docker compose pull && docker compose up -d`, or `podman auto-update`). The database is
migrated on start; before that the server copies it to `stellwerk.db.schema-<number>` next to it. The
agents reconnect on their own within 30 seconds. To decide yourself when a new version with new
features arrives, use the tag of a minor version, e.g. `tristanteu/stellwerk:0.6`, instead of `latest`.

Up to v0.5.0, `--hub-listen` (`STELLWERK_HUB_LISTEN`) only counted on the very first start. Now it
counts on every start and replaces an address or port you set by hand in `hub/config.xml`; the log
warns when that happens. If you did that, set the option to your value before updating: a hub you
limited to one address, such as a VPN's, otherwise listens on all addresses again.

**Agents.** **Devices** shows “Update available” next to an agent that is older than the server,
with a button that updates it: the agent downloads the server's version from the GitHub release,
checks it against `SHA256SUMS` and that it runs, replaces itself, and the service restarts it. So
the device needs access to github.com. **Update all** at the top of **Devices** does this for
every online agent that can. The agent must run as a service. If the checksum or the new program
fails, nothing is replaced and the old agent keeps running.

On Windows the agent takes the release's zip with both programs. Windows does not let a running
program be overwritten, but renamed: the running files move aside as `stellwerk-agent.old.exe` and
`stellwerk-agent-background.old.exe`, the new ones take their place, and the agent exits. The
task starts it again within a minute. The entry under **Settings → Apps** keeps showing the version
of the installer.

**Once, when updating from v0.5.0 or older on Windows:** the task of these versions may not start the
agent again after the update, and until it starts, nothing syncs there. So update one Windows device
first and wait until it is back before you use **Update all**. If it stays offline, sign out and in
again on it, or run the installer; the new agent then renews the task itself.

**If the new version doesn't run**, the previous one comes back by itself: until the server has
accepted the new agent, the old program stays next to it (`stellwerk-agent.previous`, on Windows the
`.old.exe` files), and after five failed starts in a row it takes its place again. **Devices** then
shows the old version and “Update available”, and the agent's log the reason. A server that cannot be
reached doesn't count as a failure. If the new version brings a newer Syncthing, the old one cannot
come back, because its Syncthing can't read the newer data; install a later, repaired version as
described below. Updating from v0.5.0 or older keeps no old program yet.

To go back by hand after a welcome, stop the agent with `service uninstall`, put the older release's
program in its place and run `service install`. This too works only between versions with the same
Syncthing; a device's page under **Devices** shows its version.

Agents before v0.1.12, and on Windows before v0.1.17, cannot update themselves. For them
**Devices** shows the command to copy instead: the install script of the server's version, given
only the server's address, which replaces the agent and keeps its pairing.

```sh
curl -fsSL https://github.com/Speicherstadt/stellwerk/releases/download/vX.Y.Z/install.sh | sh -s -- https://sync.example.org
```

On Windows the same in PowerShell with `install.ps1`. After this one update by hand, the button
does it. On Linux and macOS without access to github.com: put the new binary in
place with `install -m 755 <file> ~/.local/bin/stellwerk-agent` (on macOS also `xattr -d
com.apple.quarantine ~/.local/bin/stellwerk-agent`), as `install.sh` does, then run
`stellwerk-agent service install`, which restarts it.

Agent and server of adjacent versions work together, with one exception: agents up to v0.1.1 sign
in the older way (only via the nonce), which newer servers reject; so update those agents together
with the server. The device list shows each agent's version.

**Syncthing.** Every Stellwerk version pins one Syncthing version with its checksums. It is
updated together with Stellwerk, never on its own; Syncthing's own auto-upgrade is off.

### Going back { #going-back }

A version that has migrated the database leaves it in a form older versions refuse to open: they stop
with `the database was last used by a newer Stellwerk`. To go back anyway, use the copy from before
the migration. What you changed in Stellwerk since then is lost; the synced files are not affected.
That includes [passwords, tokens and blocked devices](#old-access).

1. Stop the server.
2. Empty `hub/` except for `cert.pem` and `key.pem`, also if the older version starts without that
   message. It may ship an older Syncthing, which would run on the newer one's index without noticing
   that it doesn't fit. The hub rebuilds the rest. First make sure that **every** drive for the hub's
   folders is mounted. With Docker Compose:

    ```bash
    docker compose stop stellwerk
    docker run --rm -v stellwerk_stellwerk:/data alpine sh -c '
      test -f /data/hub/cert.pem && test -f /data/hub/key.pem &&
      find /data/hub -mindepth 1 -maxdepth 1 ! -name cert.pem ! -name key.pem -exec rm -rf {} +'
    ```

3. If the older version stops with that message, put the copy in place of the database. The message
   names the copy that fits. v0.5.0 only says `migration … was previously applied but is missing`; its
   copy is `stellwerk.db.schema-6`.

    ```bash
    docker compose stop stellwerk
    docker run --rm -v stellwerk_stellwerk:/data alpine sh -c '
      cd /data && test -f stellwerk.db.schema-6 &&
      cp stellwerk.db.schema-6 stellwerk.db.new && chown 65532:65532 stellwerk.db.new &&
      rm -f stellwerk.db-wal stellwerk.db-shm && mv stellwerk.db.new stellwerk.db'
    ```

4. Enter the older version as the image's tag, e.g. `tristanteu/stellwerk:0.6.1`, and start it.

Agents don't go back by themselves. You can delete the copies once you no longer need them.

## Backup and restore { #sichern-und-wiederherstellen }

Everything the server knows is in its data directory (`/data` in the container):

| Path | Contains | Back up |
|---|---|---|
| `stellwerk.db` | devices, folders, shares, sessions, activity (SQLite) | **yes**, with `stellwerk backup` |
| `hub/cert.pem`, `hub/key.pem` | the hub Syncthing's identity | **yes**, with `stellwerk backup` |
| the rest of `hub/` | the hub's configuration and index | **no, never**: both are rebuilt, and an old index can make the hub delete files on the devices or withhold changes |
| `folders/` | the hub's copy of every folder, with `.stversions` | only the old versions in `.stversions`, if you need them; the devices have the current files |
| `syncthing-bin/` | the downloaded Syncthing | no |

`stellwerk backup <directory>` writes the first two into a new directory, also while the server runs:

=== "Docker Compose"

    ```bash
    name=stellwerk-$(date +%F-%H%M)
    docker compose exec -T stellwerk stellwerk backup /tmp/$name
    docker compose cp stellwerk:/tmp/$name .
    ```

    The copy in the container's `/tmp` goes away when the container is recreated.

=== "Podman Quadlet"

    ```bash
    name=stellwerk-$(date +%F-%H%M)
    podman exec systemd-stellwerk stellwerk backup /tmp/$name
    podman cp systemd-stellwerk:/tmp/$name .
    ```

=== "Binary"

    ```bash
    sudo -u stellwerk stellwerk --data-dir /srv/stellwerk backup /srv/stellwerk/backup-$(date +%F-%H%M)
    ```

The directory contains the hub's private key and the hashes of the password and tokens. Only its owner
can read it; keep it that way where you store it. An existing directory is never overwritten.

The current files are not in the backup: the hub fetches them from the devices. Only the server has the
old versions. To keep them as well, back up the `.stversions` directories, also while the server runs:

```bash
docker run --rm -v stellwerk_stellwerk:/data:ro -v "$PWD":/backup debian:stable-slim \
  sh -c 'cd /data && tar czf /backup/stellwerk-versions.tgz folders/*/.stversions'
```

**If you have a copy of the whole data directory**, made while the server was stopped, or a backup made as
this page described up to v0.5.0, take only the parts from it that the commands above back up:
`stellwerk.db` (with `stellwerk.db-wal`, if it is there), `hub/cert.pem` and `hub/key.pem`, and the
`.stversions` directories in `folders/`. Never put back the old index (the rest of `hub/`) or the old
files, not even together: devices that are switched off at that moment could miss later changes for good.

### Restore { #restore }

Put the backup into an **empty** data directory before the first start,
owned by the user the server runs as (UID 65532 in the container). With Docker Compose:

```bash
docker compose create stellwerk     # creates the empty volume
docker run --rm -v stellwerk_stellwerk:/data -v "$PWD/stellwerk-2027-01-31-0400":/backup:ro alpine \
  sh -c 'test -z "$(ls -A /data)" && cp -a /backup/. /data/ && chown -R 65532:65532 /data'
docker compose up -d
```

If the second command does nothing and fails, the volume isn't empty: it still holds an earlier server.

The hub then fetches the files from the devices. Devices paired after the backup have to be paired
again. If you backed up the old versions too, unpack them before the last command; they appear in the
folders' **Versions** tab again:

```bash
docker run --rm -v stellwerk_stellwerk:/data -v "$PWD":/backup:ro debian:stable-slim \
  sh -c 'tar xzf /backup/stellwerk-versions.tgz -C /data && chown -R 65532:65532 /data'
```

<a id="old-access"></a>

!!! warning "Old access counts again"

    The admin password, API tokens and blocked or removed devices are as they were in the backup. If you
    changed one of them since, for example because a token leaked,
    [set a new password](#das-admin-passwort-zurucksetzen), which also revokes every token, and block or
    remove those devices again.

!!! danger "Never put back the old files of `folders/`"

    The hub takes old files for new ones. They can then **replace newer files on the devices**, without a
    conflict copy. The one exception is a folder whose files no device has any more; check that first,
    also on the devices that are switched off.

If the hub's identity is missing, the hub gets a new device ID. The server passes it to every agent
with the next desired state, so those devices follow without pairing again. Android phones have no
agent and keep the old ID: remove them in the UI and [add them again](user-guide.md#android-phone).

### Moving to another server { #moving }

Stop the old server for good after the backup, [restore](#restore) on the new one, and point the DNS
name at it. Two servers with the same hub identity must not run at the same time. If the
hub address changes, set the new `STELLWERK_HUB_ADDRESS`; the agents get it with their next
desired state. If the web address changes, the agents keep using the old one from `agent.json`:
pair them again, or change `server` in `agent.json` and restart the agent.

## Resetting the admin password { #das-admin-passwort-zurucksetzen }

On the server: `stellwerk set-password` (in the container: `docker compose exec -T stellwerk
stellwerk set-password <<< 'new password'`). It signs out every session.
