---
title: Overview
description: >-
  How Stellwerk works in one minute: server, hub Syncthing and agents on Linux, Windows and
  macOS. Overview of all pages of the documentation.
---

# Overview

**Keep files up to date on every computer in your business, without a cloud and without a file server.**
Project folders, templates and plans get to the office PC, the boss's laptop and the notebook at
the construction site; a PC that was switched off catches up as soon as it's back on.

Stellwerk is a central web UI for Syncthing on your own server. You pair a device once and then
decide in one place which folders it gets, in which direction and under which path. Every device is
set up automatically; nobody clicks “accept” on every PC.

![Stellwerk overview: a matrix of folders and devices with the server's column, live status and a draft of two changes](screenshot.png)

**Try it:** the <a href="demo/">demo</a> shows the UI with sample data in your browser, without a
server.

## How it works in one minute { #so-funktioniert-es-in-einer-minute }

```mermaid
flowchart LR
    UI["Web UI<br/>(your browser)"] -- HTTPS --> Z
    subgraph Server
        Z["Stellwerk server<br/>web UI, database,<br/>desired state"] -- REST API --> H["Hub Syncthing<br/>full copy of every folder"]
    end
    subgraph "Every device"
        A["stellwerk-agent"] -- REST API --> S["own Syncthing"]
    end
    A -- "WebSocket (HTTPS)<br/>desired state, status" --> Z
    S -- "Syncthing protocol (TLS)<br/>files" --> H
```

- The **Stellwerk server** runs on your server. It stores which folder goes to which device and
  turns that into a *desired state* for each device.
- A small **agent** runs on every computer (Linux, Windows, macOS). It brings its own Syncthing,
  gets its desired state from the server and sets up its Syncthing accordingly. Android phones
  use the app Syncthing-Fork instead ([Adding an Android phone](user-guide.md#android-phone)).
- A **hub Syncthing** on the server is a member of every folder and keeps a full copy with
  versions. The devices sync with the hub, so even two PCs that are never on at the same time get
  each other's changes.
- **Syncthing transfers the files**, encrypted and directly between device and server.
  Stellwerk only controls Syncthing; it never touches your files, except when you resolve a
  conflict or restore a version.

## Where to go next? { #wie-geht-es-weiter }

| If you want to … | Read |
|---|---|
| see it right in your browser, without a server | <a href="demo/">Demo without a server</a> |
| try it out and sync a first folder | [Getting started](getting-started.md) |
| know what each part of the UI does | [User guide](user-guide.md) |
| run the server properly: container, reverse proxy, backups, updates | [Installation](installation.md) |
| look up an option, a port or a file | [Reference](reference.md) |
| know who can access what | [Security](security.md) |
| fix something that doesn't work | [Troubleshooting](troubleshooting.md) |
| understand the design: protocol, reconciler, data model | [Architecture](architecture.md) |
| build, test or change Stellwerk | [Development](development.md) |

## Status { #stand }

Stellwerk is before v1.0. The server, the agent with its service and the Windows installer,
pairing with a code or on the LAN, the matrix, the live status, conflicts, versions and
ignore patterns work and are tested against real Syncthing instances on Linux, Windows and
macOS. Every release publishes the image `tristanteu/stellwerk` and the agents on
[GitHub](https://github.com/Speicherstadt/stellwerk/releases); the agents update themselves from
the UI on all three systems. See the [roadmap](architecture.md#roadmap).
