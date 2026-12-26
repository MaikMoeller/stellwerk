# Getting started

This page takes you from zero to a first folder synced between a server and a device, on the
shortest path that you can still leave as it is. For a server that can be reached from the
internet, read the [Installation](installation.md) afterwards; it adds TLS, backups and updates.

**You need**

- a **server** that is always on: Linux with Docker or Podman (a NAS, a mini PC, a
  VPS);
- one or more **devices** that should sync: Linux, Windows or macOS, and Android phones with
  Syncthing-Fork ([Adding an Android phone](user-guide.md#android-phone));
- the devices must reach the server on two ports: the web port (8080, or 443 behind a
  proxy) and the hub's sync port (22001).

## 1. Start the server { #1-die-zentrale-starten }

On the server, create a `compose.yaml` in a new directory. Replace `nas.local` with the name or
IP address at which your devices reach the server:

```yaml
services:
  stellwerk:
    image: tristanteu/stellwerk
    restart: unless-stopped
    ports:
      - "8080:8080"     # web UI and agents
      - "22001:22001"   # the hub's sync port
    environment:
      STELLWERK_HUB_ADDRESS: tcp://nas.local:22001
    volumes:
      - stellwerk:/data
volumes:
  stellwerk:
```

```bash
docker compose up -d
docker compose exec -T stellwerk stellwerk set-password <<< 'a long password'
```

Open `http://nas.local:8080` and log in with this password. The overview shows
**Getting started**, as there are no devices and no folders yet. This page creates the folder first;
pairing first works just as well.

!!! warning "Warning"
    Port 8080 without TLS is fine for a first try on your own network. Before you open it to the
    internet, put a reverse proxy with HTTPS in front of it: the password and the devices' sign-in
    go through this port. See [Reverse proxy](installation.md#reverse-proxy-and-tls).

## 2. Create a folder { #2-einen-ordner-anlegen }

Click **New folder** and give it a name like `Documents`. The server now keeps an empty folder
with versions; no device has it yet. Once a device is paired, **New folder** can also pick an
existing folder on it right away (see [Picking a folder on a
device](user-guide.md#picking-a-folder-on-a-device)).

## 3. Pair a device { #3-ein-gerat-koppeln }

In the UI, click **Pair device**, choose the device's operating system and copy the command. It
looks like this, with a one-time code that's valid for 15 minutes:

```bash
curl -fsSL https://github.com/Speicherstadt/stellwerk/releases/download/vX.Y.Z/install.sh | sh -s -- http://nas.local:8080 K7Q2-MX9P-41TZ
```

Run it on the device in a terminal, as your normal user (no `sudo`, no administrator); on
Windows the dialog shows a command for PowerShell. It downloads the agent in the server's
version and runs `stellwerk-agent join`, which saves the server and a new key for the device,
and then `stellwerk-agent service install`, which starts the agent now and at every login. With
an agent you built yourself, you run these two directly:
`stellwerk-agent join --server http://nas.local:8080 K7Q2-MX9P-41TZ && stellwerk-agent service install`.
On first start the agent downloads its own Syncthing (about 15 MB), which takes a
moment.

The dialog in the UI notices the new device by itself and asks which folders it should get.
Check **Documents** and click **Set up device with 1 folder**.

??? tip "Pairing on the LAN without a code"
    On the same network you can leave out the code: run the command without the code at the end.
    The agent shows a fingerprint like `3F2A-91BC-04DE-77A1`, and the device appears under
    **Devices → Waiting devices**; approve it there if the fingerprint matches.

## 4. Watch it sync { #4-beim-abgleichen-zusehen }

Back in the **Overview**, the row *Documents* has a cell for the new device in mode
**Both**. On the device the folder is at `~/Stellwerk/Documents`
(`%USERPROFILE%\Stellwerk\Documents` on Windows). Put a file in it: after a few seconds it is
on the server too, and about half a minute later the activity log reports that the device changed a
file in *Documents*.

Pair a second device the same way and give it the folder too: files now flow
device → server → device, even if the two devices are never on at the same time.

## Next steps { #nachste-schritte }

- Change a folder's **path** or **mode** per device: open the folder, **Devices** tab
  ([User guide](user-guide.md#folder-page)).
- Keep build output and caches out of a folder with **ignore patterns**
  ([User guide](user-guide.md#settings-rename-ignore-patterns-remove)).
- Make the server reachable from outside with TLS and set up backups
  ([Installation](installation.md)).
