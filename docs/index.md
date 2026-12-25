---
title: Keep files up to date on every computer, without a cloud
description: >-
  Stellwerk is the central web UI for Syncthing on your own server: pair devices once, set folders
  and paths in a matrix, resolve conflicts and restore versions.
image: social-preview.png
hide:
  - navigation
  - toc
---

<!-- The page to share: what Stellwerk does, in pictures. Details are on the linked pages and in
     overview.md; the images are made with `bun run screenshots` (development.md). -->

<div class="showcase-hero" markdown>

<p class="showcase-kicker">Central web UI for Syncthing, self-hosted</p>

# All folders. All devices. One place.

<p class="showcase-claim">Project folders, templates and plans in the office and on the laptop at
the construction site – up to date on every computer, with no cloud subscription, no file server
and no clicking “accept” on every PC.</p>

<a href="demo/" class="md-button md-button--primary">Try the demo</a> [Start the tour](#rundgang){ .md-button } [Install](installation.md){ .md-button } [Documentation](overview.md){ .md-button }

<p class="showcase-hinweis">Stellwerk is still in beta: <a href="installation.html#sichern-und-wiederherstellen">back up</a> before every update.</p>

</div>

<div class="showcase-shot showcase-shot--hero" markdown>
<a href="demo/">
![Stellwerk overview: a matrix of folders and devices with the server's column, live status and a draft of two changes](screenshot.png#only-light){ width="1440" height="1307" }
![Stellwerk overview in dark mode: a matrix of folders and devices with the server's column, live status and a draft of two changes](screenshot-dark.png#only-dark){ width="1440" height="1068" }
</a>
</div>

<div class="showcase-feature" id="rundgang" markdown>
<div markdown>
<span class="showcase-kicker">Matrix · folders and paths</span>

## Decide once who gets which folder { #einmal-festlegen-wer-welchen-ordner-bekommt }

A menu per cell for both directions, send only, receive only or off. You pick the local path
on a device by clicking through its directories. Changes collect in a draft and go out to all
devices as one numbered revision.

[The matrix](user-guide.md#the-matrix) · [Folder page](user-guide.md#folder-page)
</div>
<div class="showcase-shot" markdown>
![Folder page with the mode and the local path of the folder on each device](screenshot-folder.png){ width="1440" height="960" loading="lazy" }
</div>
</div>

<div class="showcase-feature showcase-feature--flip" markdown>
<div markdown>
<span class="showcase-kicker">Pair device</span>

## One command per device. Done. { #ein-befehl-pro-gerat-fertig }

Create a one-time code and run the command shown on Linux, Windows or macOS – or approve the
device on the local network without a code via mDNS. The agent runs as a normal user, brings its
own Syncthing and never touches one you already run.

[Pair device](user-guide.md#pair-device) · [Getting started](getting-started.md)
</div>
<div class="showcase-shot" markdown>
![Pairing dialog with the command for the agent and a one-time code, waiting for the new device](screenshot-pairing.png){ width="1440" height="960" loading="lazy" }
</div>
</div>

<div class="showcase-feature" markdown>
<div markdown>
<span class="showcase-kicker">Server as hub · live status</span>

## No standstill when a PC is off { #kein-stillstand-wenn-ein-pc-aus-ist }

The server is a member of every folder and keeps a full copy with versions for one year. If a
laptop is switched off while on the road, its revision waits – as soon as it's back online, it
catches up on changes and configuration by itself.

[Devices](user-guide.md#gerate) · [Architecture](architecture.md)
</div>
<div class="showcase-shot" markdown>
![Device list with devices online and offline, the folders on each device and the agent version](screenshot-devices.png){ width="1440" height="960" loading="lazy" }
</div>
</div>

<div class="showcase-feature showcase-feature--flip" markdown>
<div markdown>
<span class="showcase-kicker">Conflicts and versions</span>

## Resolve conflicts without losing files { #konflikte-losen-ohne-dateien-zu-verlieren }

If two computers changed the same file before they knew about each other, the server keeps both
versions. You see the line-by-line diff side by side and decide which one stays – or keep both.
Older versions can be restored at any time.

[Conflicts](user-guide.md#conflicts) · [User guide](user-guide.md)
</div>
<div class="showcase-shot" markdown>
![A Syncthing conflict side by side with a line-by-line diff and the choice to keep one or both versions](screenshot-conflict.png){ width="1440" height="960" loading="lazy" }
</div>
</div>

<div class="showcase-center" markdown>

## Who is it for? { #fur-wen }

</div>

<div class="showcase-cards" markdown>
<div markdown>
**🏗️ Small businesses and teams**

Project folders, plans and templates in the office and on the laptop on the road – with no cloud
subscription and no file server with VPN.
</div>
<div markdown>
**🖥️ Anyone who manages several computers**

Decide once on the server which PC gets which folder – no clicking “accept” on every single
device.
</div>
<div markdown>
**🔒 Your own server, normal files**

Syncthing transfers directly and encrypted. The files stay normal folders on every device, with
no storage format of its own.
</div>
<div markdown>
**🤖 Automation and MCP**

API tokens for scripts and a built-in [MCP server](user-guide.md#claude-code-and-other-assistants-mcp),
so assistants like Claude Code can search for and create folders.
</div>
</div>

<div class="showcase-center" markdown>

## Installed in three steps { #in-drei-schritten-installiert }

</div>

<div class="showcase-cards" markdown>
<div markdown>
**1. Start the container**

Create `compose.yaml` on a Linux server with Docker or Podman and start it.
</div>
<div markdown>
**2. Set the password**

Run `stellwerk set-password` once and open the web UI in your browser.
</div>
<div markdown>
**3. Pair devices**

Click **Pair device** in the UI and run the command on each computer.
</div>
</div>

```yaml
services:
  stellwerk:
    image: tristanteu/stellwerk:latest
    restart: unless-stopped
    ports: ["8080:8080", "22001:22001"]
    environment:
      STELLWERK_HUB_ADDRESS: tcp://nas.local:22001
    volumes: ["stellwerk:/data"]
volumes:
  stellwerk:
```

<p class="showcase-hinweis">Reverse proxy with HTTPS, Podman Quadlet, backups and updates are in the
<a href="installation.html">installation guide</a>; no server of your own? See
<a href="hosted.html">Hosted or through a partner</a>.</p>

<div class="showcase-hero" markdown>

## Your files. <span class="showcase-accent">Your server.</span> { #deine-dateien-dein-server }

<p class="showcase-claim">Open source under AGPL-3.0, free of charge. All you need is a server.</p>

<a href="demo/" class="md-button md-button--primary">Try the demo</a> [Install](installation.md){ .md-button } [Documentation](overview.md){ .md-button } [Source code on GitHub](https://github.com/Speicherstadt/stellwerk){ .md-button }

</div>
