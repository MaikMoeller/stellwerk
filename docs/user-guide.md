# User guide

What each part of the web UI does and what happens on the devices when you use it. The UI is
available in German and English; it follows the browser's language, and **DE | EN** at the bottom
of the sidebar switches it (the browser remembers the choice). Next to it, three buttons choose the
colour scheme the same way: like the system, light or dark. Below them, a box shows the server's
state, its address, the current revision and the version of the installed server, linked to its
release notes. On a phone, upright or sideways, the sidebar sits behind the menu button at the top
left; the login page has the language and colour scheme buttons too.

## Terms { #begriffe }

**Folder.** A set of files that Stellwerk syncs, such as `Documents` or `Photos`. Every folder is a
Syncthing folder with a fixed ID. It can live under a different path on each device.

**Device.** A computer running the agent, paired with the server. The server machine itself is not
a device in this sense; it is the **hub** (the **Server** column in the overview).

**Share.** Whether a folder is on a device, and how. Every share has a **mode** and a **local
path**:

| Mode | On the device | Syncthing folder type |
|---|---|---|
| **Both** | changes go out and come in | Send & Receive |
| **Send only** | changes on the device go out; changes from elsewhere are not taken over there | Send Only |
| **Receive only** | changes from elsewhere come in; local changes stay local and are not sent | Receive Only |
| **Off** | the folder is not on the device | – |

**Hub.** The hub Syncthing on the server is in every folder, always in mode Both, and keeps old
versions of changed and deleted files (one year unless the folder's
[settings](#settings-rename-ignore-patterns-remove) say otherwise). The devices sync only with the
hub, never directly with each other: the hub passes a change from one device on to all the others.
That is why a device that was off for a week still gets everything as soon as it is back on, even if
the device that made the change is off by then.

**Revision.** Every change you make (a share, a path, a new folder, a blocked device) raises the
configuration's revision number by one. Every device reports which revision it has applied, so the
UI can tell you which devices are still waiting for a change.

**Desired state.** From the revision, the server works out the full configuration each device
should have: its folders, their modes and paths, the hub as its peer. The agent brings its
Syncthing to that state. A device that was offline simply gets the latest desired state; nothing is
replayed step by step.

## Logging in { #anmelden }

There is one admin account. Its password is set on the server with `stellwerk set-password` (see
[Installation](installation.md)); the login page reminds you if none is set yet. A login lasts 30
days. **Log out** is in the box at the bottom of the sidebar. A new password logs out every session;
a page whose session has expired takes you back to the login. The same box shows whether the live
connection to the server is up (**Server online**) or being re-established.

## Overview { #overview }

![The overview](screenshot.png)

### The status line { #die-karten-oben }

Under the heading, one line sums up the state: how many devices are online, which one has been
offline the longest, how many folders there are, how much the hub holds and how much space is still
free where it keeps them, the current revision and how many devices have not applied it yet.

### The matrix { #the-matrix }

One row per folder, one column per device, plus the **Server** column to the left of the devices.

Folders are sorted by name, numbers as people count (“Site 2” before “Site 10”). A long matrix
scrolls in itself, so the device names stay on top.

- **Click a cell** and pick the mode from the menu: Both, Send, Receive or Off.
- **Changes are a draft.** They collect at the bottom of the matrix, which says what each one does
  (“Photos is new on laptop and needs 412 GB there.”). **Apply** sends them all out as one new
  revision; **Discard** forgets them. The browser tab keeps them while you look at other pages, reload
  or have to log in again; **Log out** and closing the tab forget them. A change that someone else
  made meanwhile leaves the draft. After **Apply** the matrix says that the changes are saved and on
  their way, and how many wait for a device that is offline; the cells show when they have arrived.
- **Search**: from eight folders on, a field above the matrix finds folders by name, and **Only what
  is not in sync** leaves out the rest: what is in sync, and what no device holds.
- **The Server column cannot be switched.** The hub holds every folder; its cells show **Stores**.
- **waiting** in a cell means: the device is offline and has not applied the current revision yet.
  It gets the change and then the files as soon as it is back. There is nothing else to do.
- **A percentage** in a cell (e.g. `72 %`) means that this device is not complete yet. **Click it**
  to see which files are missing ([Files that are not in sync](#why-not-100)). While anything is missing it never
  reads 100 %, however close it is. **own** in its place: the device keeps changes of its own that
  the others lack; that stays visible while the device is offline, as it last reported it, and a
  click shows it too.
- **setting up** in a cell: the device is online but has not taken the folder yet. That passes within
  seconds; if it stays, **Activity** says why.
- **Under the folder name**: its size and a badge: *In sync*, *Syncing · 72 %*, *Error* (also when
  the server itself cannot write files), *Own version* (a device that only receives keeps a version
  of its own), *Being set up*, *Server lacks 5 files* (the device that has them is offline, for
  example), *Waiting for 1 device* or the number of open conflicts. *In sync* only stands there when
  the server and every device are known to have everything, deletions included; a device that is
  offline and lacks nothing does not hold it up. Right after the server started, or when
  its state cannot be loaded, it is *State unknown*.
- **Under the device name**: online or how long offline, and its operating system.
- **On a phone held upright** the matrix turns into one block per folder with its devices as a list. Each device
  has a list to **pick its mode**; the devices without the folder are folded under **4 devices
  without this folder**. The bar with **Apply** stays at the bottom of the screen while the matrix
  is in sight, and **72 % – View files** under the device opens its files.

A cell that brings a folder to a device for the first time asks in the draft **Where does it go
on the device?**: pick the folder there with the folder button or type a path. If the field stays
empty, the path is `~/Stellwerk/<folder name>`. You can change it later on the folder page.
If the folder on the device already has ignore patterns, for example because you synced it with
Syncthing before, the server's patterns replace them: what only the old ones left out is synced from
then on. **Activity** says where the old ones are kept, so you can copy them into the folder's
settings; better do that before you add the folder. If the connection dropped at that moment,
**Activity** may miss it; the old ones are in `replaced-ignores/` all the same
([data directory](reference.md#agent-data-directory)).
Every folder needs a directory of its own on a device: the server refuses a path that another folder
already uses there, or that lies inside or above it, because files and deletions would spill from
one folder into the other. Two folders whose names give the same default path
(“Photos” and “Photos.”) need different paths. A path starts with `~/` for the home directory or at a
root (`/`, on Windows a drive like `D:\`); anything else is refused, as it would not say where.

### Needs you { #braucht-aufmerksamkeit }

Only what you have to settle, most important first, one row each with a button to the place where
you deal with it. Until you click it, the card is open when something is urgent (a conflict, an
error, a server running out of space) and otherwise folded with the number of rows. Once you fold or
unfold it, the browser keeps it that way, also when something urgent comes up. With nothing open, it says **Nothing to do.** On a new server, **Getting
started** shows the way to the first folder instead: pair a device, choose a folder, bring it to
more devices.

- **Only … left on the server**: its disk is nearly full (less than a tenth free, on a large disk
  less than 20 GB). Once it is full, no change reaches any device. To free space,
  delete leftovers under **Folders** or keep versions for a shorter time in a folder's settings.
- **… was changed on two devices at the same time**: a conflict ([Conflicts](#conflicts)).
- **… is waiting for approval**: a device in the LAN wants to pair without a code
  ([Waiting devices](#waiting-devices)).
- **Error in … on …**: Syncthing reports files it could not sync on a device or on the server, e.g.
  because a path is not writable, or a device could not set the folder up as configured. For the
  usual ones a sentence says what helps.
- **… could not apply all settings**: the same for a device as a whole, for example because its
  Syncthing does not answer. The button opens the device.
- **… notices changes only at the next scan**: Syncthing cannot watch the folder there
  ([What helps](troubleshooting.md#unwatched)).
- **… has changes of its own and does not pass them on**: a device set to Receive only changed or
  deleted files itself. **Show** opens the files with what you can do
  ([Files that are not in sync](#why-not-100)).
- **… never connected**: a device was created, but its agent never signed in.
- **… has agent …, the server …** or, for several, **… agents are older than the server**: one
  row for all of them; **Devices** updates them
  ([Updating](installation.md#updating)).

A device that is only offline is not listed: the changes for it wait on the server and are sent as
soon as it is back.

### Activity { #aktivitat }

What happened recently: devices paired, gone online and offline, files changed (“Laptop changed 18
files in Projects”, counted over 30 seconds) or deleted, with a link to **restore** them from the
versions on the server if the folder keeps any, conflicts found (many in a folder at once are one entry with their number) and resolved, versions restored, a
server running out of space, and errors with their folder and, for the usual ones, what helps.
Changes of the configuration are there too: shares, folders, devices and API tokens, with the name
of the API token when a script or an assistant made them; without one it was the browser. Grouped by
day; a time stands only where it changes. **Show older** reaches back up to 500 entries.

### Live updates { #live-aktualisierung }

The UI keeps a connection to the server and updates within a second when something changes; there
is no need to reload. The box at the bottom of the sidebar shows whether the server is online and
which revision it has. **New version – reload the page** there means that the server was updated and
the open page can no longer read what it sends.

## Devices { #gerate }

![The device list](screenshot-devices.png)

One card per paired device, devices that need you first, then the online ones, then the offline
ones; the server comes last. On top a card has the device's name and **its state in one word**:
*Error in 1 folder*, *1 own version*, *Invitation open* (a phone has not accepted a folder in its app
yet), *Update available*, *Offline for 3 days*, *Syncing · 72 %*, *Being set up*, *State unknown*,
*In sync* or *Blocked*. Below, every card has the same lines:

| Line | Says |
|---|---|
| **Now** | what the device is doing (“Receiving 18 changes · 72 %”); a blocked device has **Unblock** here |
| **Folders** | how many it holds; a folder with a problem by name (“PAW Patrol World: own version”), which leads there |
| **Agent** | its version; when an update is due, both versions and **Update** or **Update command** (only while the device is online) |
| **Seen** | when it was last connected |
| **System** | Linux, Windows, macOS or the app on a phone |

The card of the server has its **Version** and the **Address** for the devices instead of the last three.

A click on the card opens the device: its facts (status, last seen, fingerprint, Syncthing
version), the agent update with the command for agents that cannot update themselves, and its
folders with mode, path and progress. **Cards** and **List** at the top right switch to a denser
list with the same order; the browser remembers the choice. Search by name and filter by online or
offline. Rename, block and remove are in the **⋯** menu of each card, row and device page. Phones
without an agent are marked as such ([Adding an Android phone](#android-phone)).

| Action | What it does |
|---|---|
| **Rename** | changes the name only in Stellwerk; the device's hostname stays |
| **Block** | the device gets no more folders and the hub stops syncing with it; its agent is turned away. Its files stay on the device. **Unblock** brings everything back |
| **Remove …** | deletes the device from Stellwerk. The hub forgets it, its folders are no longer synced; its files stay. The hub turns its Syncthing away from then on. To use it again, pair it again |

### Pairing a device { #pair-device }

![The pairing dialog](screenshot-pairing.png)

1. **Pair device** (also in the overview). Choose the device's operating system.
2. Copy the command and run it on the device in a terminal as the normal user. It downloads the
   agent, pairs it and starts it, and it contains a **one-time code** that is valid for 15 minutes
   and works once:

    ```bash
    curl -fsSL https://github.com/Speicherstadt/stellwerk/releases/download/vX.Y.Z/install.sh | sh -s -- https://sync.example.org K7Q2-MX9P-41TZ
    ```

    On Windows the command is for PowerShell; the [installer](installation.md#windows-installer)
    also asks for the address and code. **Install the agent by hand** links to the
    [manual steps](installation.md#by-hand).
3. The dialog waits. As soon as the agent has signed in, it shows the device with its operating
   system, agent version and fingerprint and asks **Which folders should it get?** The chosen
   folders are shared in mode Both; for each, use the folder button to choose where it goes on the
   device, or leave the field empty for `~/Stellwerk/<folder name>`. If the code expires first, the
   dialog stops waiting and offers **Create a new code**.

**Later** closes the dialog; the device is paired anyway and shows up in the list.

### Waiting devices { #waiting-devices }

In the same network as the server, a device can pair without a code. `stellwerk-agent join`
(without `--server` and without a code) finds the server via mDNS and shows the device's
**fingerprint**, e.g. `9C41-07AB-E2D5-3F18`. As soon as its agent is running, it shows up under
**Devices → Waiting devices** and under **Needs you**.

**Approve** only if the fingerprint in the UI is the one the device showed: anyone in your network
can ask to be paired. **Reject** turns it away until the server restarts. Waiting devices are kept
only in memory, at most 20, and drop off the list when their agent stops.

## Adding an Android phone { #android-phone }

A phone runs no Stellwerk agent. It uses the free app **Syncthing-Fork**
([F-Droid](https://f-droid.org/packages/com.github.catfriend1.syncthingfork),
[GitHub](https://github.com/researchxxl/syncthing-android/releases/latest)), listed by Syncthing
among the [Android apps](https://docs.syncthing.net/users/contrib.html); the former official app
is discontinued. Stellwerk sets up the server for the phone; on the phone itself you do a few
taps once.

1. Install Syncthing-Fork and open it once.
2. In Stellwerk: **Pair device → Android phone**. The dialog shows a QR code with the server's
   device ID and the server's address.
3. In the app: **Devices → +**, tap the QR icon and scan the code. Under **Addresses**, enter the
   address from the dialog (for example `tcp://sync.example.org:22001`) and tap the check mark
   (**Add**). The server doesn't announce itself, so the phone needs the address.
4. The phone knocks at the server and shows up in the dialog, under **Devices → Waiting devices**
   and under **Needs you**. Compare the device ID with the one in the app (menu → **Show device
   ID**); the first two blocks are in bold. **Accept** adds it. **Reject** forgets the knock; a
   phone that keeps trying shows up again, so delete the server in the app too (open it under
   **Devices**, **Delete Device**).
   Instead of waiting for the knock, you can paste the phone's device ID into the dialog.
5. Pick the folders. **Back up the camera** is checked: a new folder *Camera &lt;name&gt;* that the
   phone only sends and the server keeps with versions (with a number behind the name if there is
   such a folder already, for example from before you removed the phone). Existing folders go to the phone as Both.
   *Send Only* sends deletions too: a photo deleted on the phone to free space goes from the
   server as well and stays only in its versions, one year by default.
6. In the app, each folder arrives as an **invitation**, a notification “Device … wants to share
   folder …”. Tap **Accept**, pick the folder on the phone (for the camera `DCIM/Camera`) and set
   the **folder type** the dialog names, e.g. *Send Only*.

The phone is listed as **Android · Syncthing-Fork · no agent**, on its card, in the list and on its
device page, which names the folder type to set in the app instead of a path. It gets folders in
the matrix like any device; a new one is again an invitation to accept in the app. Its card and the
folder page show **Invitation open**, the matrix **invited**, until the phone has taken it, then its
progress, both from the server's view.
Online and last seen come from the server's connection to the phone. **Remove** also removes the
phone from the server; delete the server in the app as well.

Whether the phone syncs only on Wi-Fi or only while charging is set in the app under **Settings →
Run conditions**. The option **Auto Accept** on the server device accepts invitations on its own,
but puts each folder in a default place with the default type, usually Send & Receive, so leave it
off for the camera.

**What Stellwerk can't do on a phone:** it can't choose the folder on the phone, set its folder
type, browse it, revert its changes or update the app. The mode in the matrix only says which
folder type to set in the app; Stellwerk doesn't see the one the phone uses. If the phone uses
another type, the server still takes what it sends, and the versions on the server keep what was
overwritten. The page of [files that are not in sync](#why-not-100) only has the server's view.

**iPhone and iPad** are not supported. Syncthing has no official app for iOS; the iOS apps on
Syncthing's [list of community apps](https://docs.syncthing.net/users/contrib.html), such as
Synctrain, come from third parties, and Stellwerk doesn't test or support them.

## Folders { #ordner }

The list of all folders with their size, their state and how many devices hold them; from eight folders
on, with the same search and filter as the matrix. **New folder**
creates one: it is on the server right away. Choose a **device** and its folder with the folder
button (or type the path), and the folder is on that device too, in mode Both; the name follows the
chosen folder. With **Only on the server for now** it is on no device until you share it in the
matrix (or when pairing a device). Under **Do not sync**, check
[templates](#settings-rename-ignore-patterns-remove) whose files should stay where they are from
the start.

### Leftovers on the server { #leftovers }

A directory on the server that no folder uses any more, usually the copy of a removed folder, is
listed under **Leftovers on the server** by its folder ID (its directory name under
`folders/` in the data directory) with its size, versions included. The card is only there
when there is something. **Delete** (the bin) removes the directory with everything in it, after
asking; this cannot be undone. Stellwerk never deletes one on its own.

### Picking a folder on a device { #picking-a-folder-on-a-device }

The folder button next to a path opens the device's folders: the server asks the agent, which lists
the subdirectories of one directory at a time, starting in the home directory. **Up one level**,
**Home folder**, the drives on Windows, or a path typed into the field followed by Enter move you
around; **Choose this folder** takes the one shown. Only folder names leave the device, never files.
The button is disabled while the device is offline, and an agent older than v0.1.6 does not answer;
type the path instead.

### Folder page { #folder-page }

![A folder page](screenshot-folder.png)

**Devices** tab: one row per device.

- **Mode**: the same choice as in the matrix.
- **Local path**: where the folder lives on this device, typed in or chosen with the folder button.
  `~` is the user's home directory, on Windows too. A new path sets the folder up again on the
  device: Syncthing scans the new place, keeps files that are already there and fetches the rest.
  The files at the old path stay where they are; Stellwerk never moves or deletes them.
- **Status**: in sync, syncing with progress, being set up, error, unknown, or how much is waiting for
  a device that is offline (*Offline · deletions pending* when only deletions are left). **View files**
  below it opens the [files that are not in sync](#why-not-100).

Changes to modes and paths are a draft as [in the matrix](#the-matrix): **Save** applies them as one
revision, **Discard** forgets them.

The **Server** row shows the hub's copy with versions, or what is wrong with it: an error, or how many
files it lacks.

**Versions** tab: every file the hub has older versions of, as a tree of its directories. When a
device changes or deletes a file, the hub keeps the previous version; the line above the tree says
how long it keeps them and how far back the oldest goes.

- **Find a file**: search by path, or tick **Deleted only** for the files that are no longer in the
  folder. A deleted file is crossed out and marked *deleted*.
- **Look at a version**: click a file to see its versions, then **View**. Text shows next to the
  file in the folder now, with the changed lines marked; **Download** saves the version as a file.
- **Restore one version**: **Restore** next to it, or **Restore this version** in the view. The
  chosen version becomes the current file; the file it replaces becomes a version itself, so a
  restore can be undone.
- **Restore several files**: tick files or whole directories; **Restore newest versions** gives each
  ticked file its newest version back, so a deleted directory comes back in one step. A ticked file
  that still exists goes back to its previous version too; the dialog counts both and lists the
  files. To bring back only deleted files, tick **Deleted only** first. Changing the search or the
  filter clears the selection, so nothing hidden is restored.

The devices get restored files with the next sync.

**Conflicts** tab: this folder's open conflicts ([Conflicts](#conflicts)).

### Settings: rename, versions, ignore patterns, remove { #settings-rename-ignore-patterns-remove }

- **Rename** changes the folder's label everywhere. Paths and the Syncthing ID stay. A
  name has at most 100 characters, and no two folders share one (upper and lower case count as the
  same).
- **Ignore**: files that should not be synced, one pattern per line, the same on every device and
  on the server. The syntax is Syncthing's
  ([Ignoring Files](https://docs.syncthing.net/users/ignoring.html)), for example:

    ```
    node_modules/
    target/
    *.log
    .DS_Store
    ```

    Ignored files are not deleted where they are; they are just no longer synced. Files whose
    pattern starts with `(?d)`, as in the template **System files**, are the exception: when
    their directory is deleted on another device, Syncthing deletes them with it, even if other
    ignored files keep the directory.
- **Templates** above the patterns add ready-made lines for what hardly anyone wants to sync:
  **Game (Proton)**, **System files** (such as `.DS_Store`, `Thumbs.db` and trash folders),
  **Development** (such as `node_modules` and `target`) and **Temporary files** (lock files of
  Word and LibreOffice, `*.tmp`, unfinished downloads). The templates only fill in the
  field; **Save patterns** applies it. If someone else changed the patterns while you
  were editing them, the page says what they added and removed; load their patterns or keep your
  text, then save. The last three apply in every subfolder, and exceptions of
  your own (`!…`) stay in front of them and win.
- **Game (Proton)** ignores Proton prefixes: a prefix holds the game's settings, drivers and
  shader cache for the device that created it, so a PC's resolution or frame limit would
  otherwise end up on a Steam Deck. When the server finds prefixes in the folder (a directory with
  `drive_c/` and `system.reg`), the template names exactly those and offers another one once
  the server finds it; otherwise it ignores every subfolder called `prefix` or `pfx`. The save
  games in it are ignored too: [Spielstand](https://github.com/firsttris/spielstand) transfers
  those, and two programs writing the same file would only make conflicts.
- **Exclusions from other programs** don't show up here: a program on a device that transfers some
  files itself (for example [Spielstand](https://github.com/firsttris/spielstand) with save games)
  asks the agent on that device to leave exactly those files alone
  ([Reference](reference.md#exclusions-from-other-programs)).
- **Versions on the server** sets how long the hub keeps earlier states of changed and deleted
  files: off, 30 or 90 days, one or three years (one year for a new folder), staggered so that
  older times keep fewer versions. Keeping them shorter asks first, because Syncthing deletes the
  older ones at its next cleanup. **Off** also asks: new changes are no longer kept, and the
  versions already there stay on the server but are no longer listed.
- **Remove folder** stops syncing everywhere and removes it from the server's configuration. The
  files on the devices stay. A dialog asks what happens to the copy on the server: by default it
  stays, with its versions, and shows up under [Leftovers on the server](#leftovers), so a folder
  removed by mistake can still be fetched from there. Ticking **Also delete the copy on the server
  with all versions** deletes it once the server's Syncthing has let go of the folder; if that takes
  longer than 30 seconds, the folder is removed all the same, the copy stays under Leftovers on the
  server, and a message says so.

### Files that are not in sync { #why-not-100 }

A click on the percentage or on **own** in the matrix, on **View files** on the folder page or on
**Show** under **Needs you** opens a page with the files of that folder that are not in sync on that
device. The numbers at the top count them; the tree below shows where they are, with
a sign in the column of the side it concerns. An empty cell means: nothing is wrong on that side.

| Sign | Meaning |
|---|---|
| ≠ different | The device, which only receives, changed the file itself. |
| ↓ still to come | The file, or its deletion, is on its way. Nothing to do, unless the device only sends in this folder: then it takes nothing over. |
| ✕ missing | Under the device: deleted there, or excluded by an ignore pattern or a program ([Exclusions from other programs](reference.md#exclusions-from-other-programs)). Under **Server**: only the device has the file. |
| ⚠ error | The device could not write the file, e.g. without permission or space. Fix the cause there; then it carries on by itself. |
| ⧉ conflict copy | Two devices changed the file at the same time ([Conflicts](#conflicts)). |

A directory shows its worst sign and how many files have it. Directories where only files are still
to come start folded. The page lists up to 5,000 files.

A click on a file says what is wrong with it and **what you can do**, then shows both versions (date,
size, who changed it), which one is newer, and for an error the message of Syncthing. A failed file
is tried again by itself, within about an hour.

While the device is offline, does not answer or has no current agent, a line at the top says so, and
you see the server's view only: the device's own changes then show as ↓, and the line says how many
it last reported. The reason for a file appears once the device answers.

**Changes on a device that only receives** are neither passed on nor overwritten; the matrix shows
**own** until you decide. Both buttons under such a file need the device online with a current
agent. They act on all of the device's own changes in the folder, say how many files that is and ask
before anything happens:

- **Use the device's version everywhere** sets the device to **Both** in this folder. Its changes and
  deletions go to every device, now and from then on; where versions differ, the newer one wins and
  the other stays as a conflict copy. Set it back to Receive only later if you want.
- **Get the server's version** replaces the device's own changes and removes files only the device
  has. Stellwerk first puts a copy of each changed or added file into `.stversions` inside the folder
  on the device (`name~YYYYMMDD-HHMMSS.ext`, time in UTC). If a changed file cannot be copied,
  nothing is replaced and an error names it.

## Conflicts { #conflicts }

![A conflict](screenshot-conflict.png)

A conflict happens when two devices change the same file before one of them has seen the other's
change. Syncthing then keeps both: the version that won keeps the name, the other becomes a
*conflict copy* (`config.sync-conflict-20261012-103112-WORKBEN.ts`). Stellwerk finds these copies on
the server and lists them here, grouped by folder, with both sides next to each other and a
line-by-line diff for text files up to 256 KB and 2,000 lines. If the current file was deleted, the
copy is shown in full.

| Choice | Result |
|---|---|
| **Keep this version** (left, current) | the copy is removed; it goes into the versions |
| **Keep this version** (right, the copy) | the copy gets the file's name; the current file goes into the versions |
| **Keep both** | the copy is renamed next to the file to `name.<device>.ext`, e.g. `config.workbench.ts` |

With several conflicts in a folder, **Resolve all** above them decides once for all: the newer
version of each, both, the current or the other version. It asks first. A file that was deleted
meanwhile comes back with the newer version; with the current version its conflict stays open.

The change happens on the server and is synced from there to every device. A discarded
side can be restored in the **Versions** tab until the maximum age set under **Versions on the
server**, even where other versions of the file are thinned out; the same goes for a file you
replaced by restoring an older version. If the folder keeps no versions, it stays in the directory
`.stversions` on the server, as the text under the conflict says.

## API tokens { #api-tokens }

**API tokens** in the sidebar: tokens for scripts and AI assistants such as Claude Code. Give a
token a name (where it is used) and a scope and click **Create token**. The token (`stw_…`) is shown
only this once; copy it then. Only its hash is stored, so a lost token cannot be shown again: revoke
it and create a new one.

| Scope | May |
|---|---|
| **Read** | the overview, the live status, the activity, the leftovers on the server and the folders on a device (the folder picker) |
| **Manage** | also create and rename folders, set ignore patterns and apply shares |

Removing or blocking devices, pairing, deleting folders or leftovers, conflicts, versions
(restoring them and how long the server keeps them) and the tokens themselves need the login in
the browser, whatever the scope. The list shows when each token was
created and last used. **Revoke** turns it away at once. A new admin password revokes every token.

A token is sent as `Authorization: Bearer stw_…`:

```sh
curl -H "Authorization: Bearer stw_…" https://sync.example.org/api/overview
```

### Claude Code and other assistants (MCP) { #claude-code-and-other-assistants-mcp }

The server is an [MCP](https://modelcontextprotocol.io) server at `/mcp`, so an AI assistant can set
up syncing for you: “Sync Game of Thrones from the NAS to my laptop.” After you create a token, the
page shows the command that adds it to Claude Code:

```sh
claude mcp add --transport http --scope user stellwerk https://sync.example.org/mcp \
  --header "Authorization: Bearer stw_…"
```

`claude mcp list` should then show `stellwerk … Connected`. Other MCP clients take the same URL and
the same header (transport “Streamable HTTP”). The server speaks MCP 2026-07-28, which needs no
handshake, and for older clients 2025-11-25 down to 2024-11-05.

| Tool | Does | Scope |
|---|---|---|
| `list_devices` | the paired devices, online or not | Read |
| `list_folders` | the folders with their size on the server, ignore patterns and conflict copies, and per device the mode, path, sync state, what is still missing, files that failed and why the folder stopped | Read |
| `list_activity` | what happened recently, newest first: devices online and offline, files changed and deleted, conflicts, errors, low space on the server, and who changed the configuration (with the API token's name) | Read |
| `browse_device` | the subdirectories of a directory on a device that is online, like the folder picker | Read |
| `search_device` | directories on a device that is online, by name (“game of thrones” finds `Game.of.Thrones.S01`), from the home directory or a given path | Read |
| `preview_shares` | checks a draft of modes and paths and describes it, with the folder's size; changes nothing | Read |
| `create_folder` | a new folder on the server | Manage |
| `update_folder` | renames a folder or replaces its ignore patterns (“leave out `node_modules`”) | Manage |
| `apply_shares` | applies the draft as one revision, like **Apply** in the matrix | Manage |

The assistant is instructed to show you the preview, including how much space the folder needs on
the server and on each receiving device, before it applies anything; Claude Code also asks before
every tool that changes something. Applying only changes the configuration: if you set a folder on
a device to **Off**, its files stay where they are. A device has to be online to be searched or
browsed; an agent older than v0.1.10 does not answer a search.

An assistant can see conflict copies in `list_folders`, but not resolve them.

## What happens on a device { #was-auf-einem-gerat-passiert }

- The agent runs in the background as the user who installed it, without administrator rights
  ([Installation](installation.md#running-in-the-background)).
- It has its **own Syncthing** with its own configuration and its own ports in its data directory.
  A Syncthing you already use is not touched; the two run side by side.
- Its Syncthing talks only to the hub. The devices need no open port; they connect outward to the
  server.
- When the configuration changes, the agent changes its Syncthing's configuration: it adds, changes
  or removes folders. It never deletes files. A folder set to **Off** is no longer synced, and its
  files stay on the disk.
- The devices keep no versions themselves; the server does that.

### The tray icon on Linux { #tray-icon }

On Linux the agent shows an icon in the panel's tray (system tray, notification area): a rounded
square in the color of its state with a white folder in it.

| Icon | |
|---|---|
| green | connected to the server, every folder in sync |
| blue | connected, a folder is syncing or still has files to fetch |
| grey | not connected yet, or the server is not reachable and the agent keeps trying |
| orange | the device waits for approval on the server; the tooltip shows its fingerprint |
| red | the server turned the agent away, a folder has an error or files that failed to sync, or applying the configuration failed |

An orange or red icon asks the panel for attention; the tooltip says which folder and why. The
menu opens the server's web UI, lists each error and each folder with its state, and shows the
device name and the agent's version. The device name is the one the agent suggests (the hostname);
if you renamed the device in the UI, the menu still shows the hostname. The texts are in German if
the session's language is German, otherwise in English.

The icon appears when the agent runs as your user with a session bus, which is what
`stellwerk-agent service install` sets up: a systemd user service. It needs a
panel that shows StatusNotifierItems: KDE Plasma does; GNOME needs the AppIndicator extension
(Ubuntu has it switched on). If the service starts before you log in (lingering), the icon appears
when the panel starts, and again after the panel restarts. Without such a panel, or if you run the
agent as a system service of your own (it has no session bus), there is no icon and the agent works
without it. To leave it out, add `Environment=STELLWERK_TRAY=0` with
`systemctl --user edit stellwerk-agent` and restart the service. macOS and Windows have no icon
yet; [`stellwerk-agent status`](reference.md#agent) shows the same on every system.

### Scripts and assistants on a device { #scripts-and-assistants-on-a-device }

On the device itself, `stellwerk-agent status` tells a script or an assistant such as Claude Code
whether the agent is connected and each folder in sync, without a token and without the server.
`--json` prints it for programs, and the exit code says it in one number, `0` for in sync. See
[Reference](reference.md#agent) for the fields and codes.
