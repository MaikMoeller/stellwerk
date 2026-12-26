# Troubleshooting

## Where the logs are { #wo-die-logs-liegen }

| What | Where |
|---|---|
| Server (container) | `docker compose logs stellwerk`, `journalctl -u stellwerk` with Quadlet |
| Server (binary with systemd) | `journalctl -u stellwerk` |
| Hub Syncthing | `hub/stellwerk-syncthing.log` in the server's data directory |
| Agent on Linux | `journalctl --user -u stellwerk-agent` |
| Agent on macOS and Windows | `agent.log` in the [agent's data directory](reference.md#agent-data-directory) |
| the device's Syncthing | `syncthing/stellwerk-syncthing.log` in the agent's data directory |

More detail: set `RUST_LOG=debug` for the server (an entry under `environment:`), or, after
`service uninstall`, run the agent in the foreground with `RUST_LOG=debug stellwerk-agent run`.

## Pairing { #koppeln }

**The pairing dialog keeps waiting.**
The agent has not reached the server. Look at its log on the device (“Zentrale” is the server's
internal name):

- `connection to the Zentrale failed`: the address in the command cannot be reached from the
  device. The dialog takes the address from the browser's address bar; if you opened the UI as
  `localhost` or through an address the device cannot reach, pair with `--server` set by hand.
- a certificate error: the device does not trust the proxy's certificate because it comes from a
  private CA (e.g. Caddy's `tls internal`). Give the server that CA with `--ca-cert` and create a
  new code: the command then contains the CA's fingerprint (see
  [Behind a private CA](installation.md#behind-a-private-ca)). Or use a certificate from a public
  CA.
- `the Zentrale turned the agent away`: the code has been used or is older than 15 minutes. Create
  a new one and run `join` with it again; the device keeps its key.

**`join` without `--server` finds no server.**
mDNS only works in the same network segment and not from a container with port mapping (see
[LAN pairing from a container](installation.md#lan-pairing-from-a-container)). Guest networks and
some Wi-Fi access points block multicast. Give `--server` instead; approval works just the same.

**A device does not show up under Waiting devices.**
It only shows up while its agent is running (`service install` after `join`), and only if LAN
pairing is on (`--lan-pairing`). A rejected device stays rejected until the server restarts.

## Syncing { #abgleich }

**A cell shows “waiting” for a long time.**
The device is offline, or its agent is not running. It applies the change as soon as it is back.
On the device: is the service running (`systemctl --user status stellwerk-agent`, the Task
Scheduler on Windows, `launchctl print gui/$(id -u)/io.github.firsttris.stellwerk.agent` on macOS)?

**The device is online, but no files arrive.**
The configuration has arrived, but the device's Syncthing cannot reach the hub. Check from the
device whether the hub address is reachable (`nc -vz sync.example.org 22001`, or
`Test-NetConnection sync.example.org -Port 22001` on Windows):

- hub port 22001 is not open in the server's firewall or not mapped in the container;
- `STELLWERK_HUB_ADDRESS` is not set, so the devices try the container's hostname. Set it to the
  server's public name and port.

**After an update, the server or an agent takes long to start.**
Syncthing is probably migrating its database, which can take many minutes with a lot of files. The
log then says `Syncthing is still starting` every minute. Let it finish: if you stop it, the folder
it is working on starts over. Until then the web UI doesn't answer, or `stellwerk-agent status` says
that the agent is not running.

**“another Syncthing still runs with …”**
The agent or the server was killed and left its Syncthing running. The message names the directory.
Look for the process that has it after `--home` (`ps ax | grep -- --home`), end that one with `kill`,
and start again. A Syncthing with another `--home` is not Stellwerk's; leave it alone.

**“notices changes only at the next scan”**{ #unwatched }
Syncthing cannot watch the folder and finds changes only when it scans it, once an hour. The message
says why:

- `Please increase inotify limits`: Linux allows only so many watched directories and watchers. Raise
  both on the machine named in the message; for the server in a container that is the host:

    ```sh
    printf 'fs.inotify.max_user_watches=524288\nfs.inotify.max_user_instances=512\n' \
      | sudo tee /etc/sysctl.d/90-stellwerk.conf
    sudo sysctl --system
    ```

- `permission denied`: a single directory that the agent cannot read stops the watching of the whole
  folder. Make it readable, or exclude it with an ignore pattern.

The message can stay for a while after that: Syncthing tries again by itself, after a minute at first
and at the latest after about an hour.

**On Linux the agent stops when I log out.**
That is how systemd user services work. `loginctl enable-linger $USER` keeps it running.

**“Error in … on …” under Needs you.**
Syncthing on that device could not sync some files. The text says why; the most common reasons:

- *path is not writable*: the folder's local path does not exist or belongs to another user.
  Change it on the folder page, **Devices** tab.
- *folder marker missing*: the folder's directory was deleted or a drive is not mounted. Syncthing
  stops the folder instead of treating everything as deleted. Mount the drive or set the path again.
  Don't create the directory or `.stfolder` by hand: Syncthing would then take the missing files for
  deleted and delete them everywhere. On the server, see
  [The hub's folders are missing](#hub-folders-missing).
- *cannot read the ignore patterns*: one of the folder's ignore patterns is not valid, for example
  a `[` without a `]`. The message names it. The folder does not sync on any device until you correct
  it in the folder's settings.
- *the folder has not started*: a new folder starts only once its ignore patterns are in place, so
  that nothing is synced that should stay out. The activity log says why they could not be set, for
  example because the folder's path cannot be written. It is tried again, at least once an hour.
- files that another program has open or locked (common on Windows); they are retried.

**A device stays below 100 % or shows “own” / a folder is set to “Receive only” but has local changes.**
In mode Receive only, changes on the device stay there and are not sent, and the server counts the
file as missing there. Click the percentage or **own** in the matrix: while the device is online,
a click on such a file offers to use the device's version everywhere or to get the server's ([Files that are not in sync](user-guide.md#why-not-100)).

**A file I deleted is back.**
Another device in mode Both still had it and sent it again before it learned of the deletion, or
the device that deleted it is set to Receive only. Deleted files are in the folder's **Versions**
tab; tick **Deleted only** to see just them.

## Conflicts { #konflikte }

**Why are there conflict copies at all?**
Two devices changed the same file before one of them got the other's change, typically a laptop
that was offline. Syncthing keeps both; Stellwerk shows them under **Conflicts**. Resolve them once
on the server; every device gets the result.

**The diff shows nothing.**
The file is binary or larger than 256 KB. Compare size and time, or keep both and compare on a
device.

## Server { #zentrale }

**I forgot the admin password.**
`stellwerk set-password` on the server sets a new one (in the container:
`docker compose exec -T stellwerk stellwerk set-password <<< 'new password'`).

**The login doesn't stick / I get logged out right away.**
Behind HTTPS the cookie is `Secure`: the proxy must set `X-Forwarded-Proto: https`, and you must
open the UI via `https://`. If you open it via `http://` with a proxy that claims HTTPS, the cookie
gets lost.

**Live updates don't work, the UI only updates every 30 seconds.**
The proxy does not pass WebSockets on `/api/ws` through. See the
[proxy examples](installation.md#reverse-proxy-and-tls). The agents need the same for
`/api/agent/ws`.

**The server does not start: address in use.**
Another program is using 8080 or 22001. Change `--listen` or `--hub-listen` (and then
`--hub-address`). In a container, change the port mapping instead.

**The server does not start: the database “must belong to the user Stellwerk runs as”.**
The data directory or a file in it belongs to someone else, often root after a `set-password` or a
restore as root. The message names the user ID: `chown -R <UID> <data directory>`.

**The server does not start: “could not copy the database … before updating it”.**{ #no-copy-before-update }
Before an update changes the database, the server copies it, and that failed, mostly because the disk
is full. The database is unchanged. The message says how much space the copy needs: free that much on
the disk with the data directory, for example by deleting older `stellwerk.db.schema-…` files, and
start the server again. Until then you can also keep running the previous version.

**The server does not start: “last used by a newer Stellwerk”.**
See [Going back](installation.md#going-back).

**The hub's folders are missing.**{ #hub-folders-missing }
The hub's index knows files that are not in `folders/` in the data directory. If none of the folders is
there, the server doesn't start and says `none of the hub's folders is in …`; if single ones are missing,
only those stop, with an error in the log and under **Needs you**. Nothing is deleted.

- A drive or volume is not mounted: mount it and restart the server.
- The files are lost, or you restored a backup without them: let the hub rebuild its index and fetch
  the files from the devices. First make sure that **every** drive for the hub's folders is mounted.
  Then stop the server, delete everything in `hub/` except `cert.pem` and `key.pem`, and start it. With
  Docker Compose:

    ```bash
    docker compose stop stellwerk
    docker run --rm -v stellwerk_stellwerk:/data alpine \
      find /data/hub -mindepth 1 -maxdepth 1 ! -name cert.pem ! -name key.pem -exec rm -rf {} +
    docker compose start stellwerk
    ```

    A file that was deleted while a device was offline can come back.

- The log says that only the marker `.stfolder` is missing and files are there: check that the files are
  complete, then follow the same steps. The hub creates the marker again.

Never create the missing directories or `.stfolder` by hand while the hub still has its index: it would
delete the missing files on every device.

## Starting over on a device { #auf-einem-gerat-neu-anfangen }

```bash
stellwerk-agent service uninstall
rm -rf ~/.local/share/stellwerk-agent     # the data directory; for macOS and Windows see the reference
```

Remove the device in the UI and then pair it again. The synced folders stay where they are; if the
device gets them again under the same paths, Syncthing matches the existing files instead of
downloading them again.

## Reporting a bug { #einen-fehler-melden }

Open an [issue](https://github.com/Speicherstadt/stellwerk/issues/new) with the operating system,
the Stellwerk version (`stellwerk --version`, `stellwerk-agent --version`), what the UI showed, and
the relevant lines from the logs above.
