# Development

How the repository is laid out, how you build and run Stellwerk from source, how it is tested and
how a release is made. How a contribution comes together is described in
[Contributing](mitwirken.md), the rules for code and agents in
[AGENTS.md](https://github.com/Speicherstadt/stellwerk/blob/main/AGENTS.md); they apply to humans
too.

## Repository { #repository }

| Path | What |
|---|---|
| `crates/protocol` | the messages between agent and server and the desired state; knows devices, folders, modes and paths, not Syncthing |
| `crates/engine` | everything around Syncthing: the pinned version, download, start, REST client, reconciler, monitor, conflict and version files |
| `crates/agent` | `stellwerk-agent`: pairing, the connection to the server, the background service, `status`, the tray icon on Linux; `src/bin/background.rs` is the Windows program without a console |
| `crates/zentrale` | `stellwerk`: the Stellwerk server — axum server, SQLite store with migrations, derivation of the desired state, hub, live status, pairing, mDNS, the embedded UI |
| `web/` | the web UI: React (built with the TanStack Redact runtime), TanStack Router and Query, Tailwind, Paraglide; colours and fonts from [`@firsttris/design`](https://github.com/firsttris/design) (see [The look](#the-look)); `src/demo/` contains the demo data |
| `e2e/` | Playwright tests and the screenshots, against the UI in demo mode; `tests/server/` against the normal build |
| `docker/Dockerfile` | the server's image |
| `installer/windows/` | the NSIS script of the Windows installer |
| `scripts/` | the smoke tests for service and installer that CI runs on real systems |
| `docs/` | this documentation (MkDocs Material) |

## Prerequisites { #voraussetzungen }

- Rust stable (the workspace needs at least 1.94, edition 2024)
- [Bun](https://bun.com) (the version in `packageManager` of `package.json`): installs the packages
  and runs the scripts, Vite and the Playwright runner
- for the docs: Python and `pip install -r requirements-docs.txt`
- for the dependency check: `cargo install --locked cargo-deny`

## Building { #building }

```bash
bun install
bun run --filter web build       # web/dist, embedded in the server's release build
cargo build --release            # target/release/stellwerk and stellwerk-agent
docker build -f docker/Dockerfile -t tristanteu/stellwerk .   # the image, with UI
```

A release build of the server made before `web/dist` existed answers every page with a note to
build the UI first. Debug builds read `web/dist` from disk at runtime.

## Running locally { #lokal-starten }

**Just the UI**, with demo data, without Rust or Syncthing:

```bash
bun run dev:demo                 # http://localhost:5173
```

**A real server and an agent** on one machine, with ports that don't get in the way of a
Syncthing you run yourself:

```bash
# once: the admin password
cargo run -p stellwerk-zentrale -- --data-dir /tmp/stw/zentrale set-password <<< 'dev'

# terminal 1: the server (:8080) and the UI with hot reload (:5173, /api forwarded to :8080)
bun run dev

# terminal 2: an agent, after “Pair device” in the UI
cargo run -p stellwerk-agent -- --data-dir /tmp/stw/agent join --server http://127.0.0.1:8080 <CODE>
cargo run -p stellwerk-agent -- --data-dir /tmp/stw/agent run --name dev-agent
```

`bun run dev` runs `bun run --parallel dev:server dev:web`: `dev:server` is
`cargo run -p stellwerk-zentrale -- --data-dir /tmp/stw/zentrale --listen 127.0.0.1:8080
--hub-listen tcp://127.0.0.1:22101 --lan-pairing false`, `dev:web` the Vite dev server
(`bun run --cwd web dev`; under `bun run --filter` it would not stop with the other). Both run side
by side, each line prefixed with the name of its script, and if one exits with an error, the other
is stopped. Ctrl+C, Ctrl+Z and closing the terminal reach both, since the terminal notifies the
whole foreground process group; `fg` resumes them after Ctrl+Z. In a terminal both keep their
colors (`FORCE_COLOR`, `CARGO_TERM_COLOR`).

Two agents on one machine need two data directories. Never start a test Syncthing on 8384 or
22000, and never touch a Syncthing you didn't start yourself.

## The look { #the-look }

Colours, radii and fonts of the web UI come from [`@firsttris/design`](https://github.com/firsttris/design),
its cyan palette (`cyan.css`), shared with [Spielstand](https://github.com/firsttris/spielstand) and, with an
amber accent, with Haul and Namarr; the package checks the contrast (WCAG AA) of every token in both themes.
`web/src/styles.css` maps the package's tokens to the names the components use (`background`, `muted`, `warn` …)
in `@theme inline`, and only there: the package already defines `--muted`, `--info`, `--warn` and others on
`:root`. The theme is `data-theme` on `<html>` (`auto`, `light` or `dark`, `lib/theme.ts`);
`public/theme-init.js`, a classic script in `<head>` (the CSP allows no inline script), sets a stored light or
dark theme before the first paint. `components/sidebar.tsx` holds the sidebar's parts, built like Spielstand's,
Haul's and Namarr's: the pages, language and theme (`components/app-switches.tsx`) and the status box;
`components/layout.tsx` puts them beside the content or, on a phone (the `compact` variant), into the menu
behind the bar at the top. The login card has the same head (`components/brand.tsx`).

## Tests { #tests }

| Command | What runs |
|---|---|
| `cargo test` | each crate's unit tests and the integration tests in `crates/*/tests` against real Syncthing instances (the pinned version is downloaded once to `.syncthing-cache/`); on Linux also the tray icon on a private session bus (`crates/agent/tests/tray.rs`, needs `dbus-daemon`, skipped without it outside CI) |
| `bun run --filter web check` | Biome, `tsc --noEmit`, Vitest, `vite build` |
| `bun checks` | files over 400 lines, the UI texts, import cycles between modules (the folders of `web/src`), `let` outside tests and that `e2e/tests/accessibility.spec.ts` opens every page of the router, with the [checks from firsttris/workflows](https://github.com/firsttris/workflows#checks) and `checks.json`; older large files, texts and `let` are listed in `.checks/` and may only shrink. `bun checks pr` gives hints on the branch, such as a function that is new or has grown past 80 lines |
| `bun run e2e` | Playwright against the demo build and, in `tests/server/`, the normal build with a stand-in for the server; runner and Vite on Bun (`bun --bun playwright test`), with axe on every page in light and dark and every page at 375 px without sideways scrolling; `PW_CHROMIUM=/path/to/chrome` outside the Playwright image, `PW_PORT` if 4173 or 4174 is taken (it uses that port and the next) |
| `bun run --filter e2e test:real` | one run through the browser against the real server: log in, create a folder and a token, log out. Needs `web/dist` (`bun run --filter web build`) and then `cargo build -p stellwerk-zentrale`; it starts that build (a release build in `target/` goes first; `STELLWERK_BIN` picks another binary) in an empty directory on port 4175 (`PW_PORT`) and stops it. The CI runs it against the image, wherever that is built (`STELLWERK_URL`) |
| `zensical build --strict` | the docs, with broken links as errors |
| `cargo deny check advisories licenses sources` | the crates against `deny.toml`: open advisories in the [RustSec Advisory Database](https://rustsec.org/), licenses that don't fit [`LICENSE`](https://github.com/Speicherstadt/stellwerk/blob/main/LICENSE) and [`NOTICE`](https://github.com/Speicherstadt/stellwerk/blob/main/NOTICE), Git sources and registries other than crates.io (a copy in the repository, `path`, is not checked against advisories); an exception needs its reason in `deny.toml` |
| `bun audit` | the packages in `bun.lock` against known advisories |

The API's answers are declared twice, in Rust and in `web/src/api/types.ts`. `contract_tests.rs` in
`crates/zentrale/src/api/` fills the answers once (all but the plain list of Proton prefixes and the search on a device, which the UI does not use) and compares it with `web/src/api/contract.json`;
`contract.test.ts` beside that file reads it with the UI's schemas and fails on a field they do not
know. After a change of the API, run `UPDATE_CONTRACT=1 cargo test -p stellwerk-zentrale contract`.

The integration tests are the roadmap's milestones:

| Test | Shows |
|---|---|
| `engine/tests/phase0_gate.rs` | the reconciler sets up two Syncthings and a file arrives |
| `zentrale/tests/pairing.rs` | a device pairs with a code and syncs with the hub |
| `zentrale/tests/lan_pairing.rs` | a device without a code waits, gets approved and syncs |
| `zentrale/tests/phase1_gate.rs` | three nodes; a device that was offline catches up on files and configuration |
| `zentrale/tests/phase2_gate.rs` | a conflict is resolved on the hub and a version restored |
| `zentrale/tests/api.rs` | login, CSRF, folders, drafts and pairing codes over HTTP |

Every Syncthing in a test runs with `SpawnOptions::isolated`: random ports on 127.0.0.1, no
discovery, no relays.

## Continuous Integration { #continuous-integration }

| Workflow | When | Does |
|---|---|---|
| `ci.yml` | every push to `main` and every pull request (not for changes only to docs, skills or `.github/werkbank.json`) | Rust: fmt, clippy and tests (`cargo nextest`, each test in its own process, all at once) on Linux, Windows and macOS, then the service smoke test with the agent the tests built; web checks; `bun checks`; E2E in the Playwright image; the Docker image is built, started and used in a browser (`test:real`). A pull request runs only what it can break (`scripts/ci-changes.sh`): a change only in `web/` skips Rust (unless it is `contract.json`), one only in `crates/` skips the UI checks, and the image is built only if `docker/`, a lockfile, a `package.json`, `e2e/real` or `ci.yml` itself changed |
| `deny.yml` | pushes to `main` and pull requests that change `Cargo.lock`, a `Cargo.toml`, `deny.toml`, `bun.lock`, a `package.json` or the workflow, every Monday, or by hand | `cargo deny check advisories licenses sources` and `bun audit`; the weekly run reports new advisories when nothing in the repository changed. Not part of `ci.yml`, because `release.yml` calls that one and a new advisory shouldn't hold up a release |
| `pr-regeln.yml` | every pull request, drafts too | the pull request rules from the [Werkbank](https://github.com/Speicherstadt/werkbank), configured in `.github/werkbank.json`: title, references to issues, new dependencies, skills, hints about long functions, grown files, code without docs and fix without test ([Contributing](mitwirken.md#automatische-pruefungen)); `pr-regeln-kommentar.yml` posts the result as a comment |
| `board.yml`, `uebernehmen.yml` | issues and pull requests | move the cards on the board and handle `/übernehmen` and `/freigeben` ([Contributing](mitwirken.md#etwas-uebernehmen)); without a board in `.github/werkbank.json` they do nothing |
| `agents.yml` | pushes to `main`, from `release.yml` or by hand | the agent for each platform; on Windows also the installer and its test (silent install, restart after a crash, renewed task, failed pairing, uninstall); `SHA256SUMS` and the install scripts. On `main` it keeps the release build cache warm, and a broken release build shows up there |
| `docs.yml` | pushes to `main` and pull requests that change `docs/`, `overrides/`, `mkdocs.yml`, `requirements-docs.txt` or `web/` | builds the docs with [Zensical](https://zensical.org/), the successor of MkDocs Material (`zensical build --strict`; the date under each page is written by `scripts/docs-revision-date` from the last commit of its file, until Zensical can do it itself; the `privacy` plugin downloads fonts and the Mermaid script at build time, so the site loads nothing from third parties) as well as the demo without a server (`bun run build:demo` to `site/demo`); on `main` it publishes both to GitHub Pages |
| `screenshots.yml` | after each successful release if something the pictures show changed, or by hand: **Actions → Update screenshots** | generates the images in `docs/` from the demo data and commits them |
| `bump.yml` | by hand: **Actions → Bump version** | bumps the version and tags it, which starts `release.yml` |
| `release.yml` | a tag `vX.Y.Z`, or by hand | CI, agents, the GitHub release with the agents, then the multi-arch image on Docker Hub and GHCR; afterwards it closes the issues merged with `Umgesetzt #…` since the previous version |

The reusable parts (bump, “tested on main”, Docker release, screenshots) come from
[firsttris/workflows](https://github.com/firsttris/workflows).

The list of third-party libraries with their license texts is made with every release build, from
`Cargo.lock` and `bun.lock`, so a new dependency is in it by itself.
`scripts/third-party-licenses.py` lists the crates compiled into a program and takes the texts from
the crates; `web/licenses.mjs` does the same for the web UI during `vite build`. The agent prints
its list with `stellwerk-agent licenses`, the image has one at
`/usr/share/doc/stellwerk/THIRD-PARTY-LICENSES.txt`
([`NOTICE`](https://github.com/Speicherstadt/stellwerk/blob/main/NOTICE)). A library without a
license text fails CI, except an MIT package of the web UI: it gets the standard text with its author. To see an agent's list from a build of your own:

```sh
scripts/third-party-licenses.py stellwerk-agent x86_64-unknown-linux-gnu > /tmp/licenses.txt
STELLWERK_LICENSES=/tmp/licenses.txt cargo run -p stellwerk-agent -- licenses
```

Actions and shared workflows are pinned to a commit, with the version as a comment behind it
(`actions/checkout@3d3c… # v7.0.1`), so moving that tag changes nothing here. The workflows of the
Werkbank need the same commit once more as `werkbank-ref`, because they fetch their scripts from
there. Renovate raises all of it: third-party actions once a month, the shared workflows in a pull
request of their own that waits for a person. The actions a shared workflow uses itself still
follow tags; they can only be pinned in its own repository.

## Making a release { #ein-release-machen }

1. **Actions → Bump version → patch/minor/major.** This sets the version in `Cargo.toml`,
   `web/package.json` and `e2e/package.json`, commits and tags `vX.Y.Z`.
2. The tag starts `release.yml`, which runs nothing twice. `tested-on-main.yml` from
   firsttris/workflows checks whether CI on `main` was green for the commit before the release
   commit, which only bumps the version; only if not does the release run CI first. The agents are
   built from the start. Once they are built and the checks passed, the GitHub release gets the agents,
   the Windows installer, the install scripts and `SHA256SUMS`. Only then the image is published, so
   `latest` never points to a version whose agents cannot be downloaded: `tristanteu/stellwerk` and
   `ghcr.io/speicherstadt/stellwerk` for `linux/amd64` and `linux/arm64` (tags `x.y.z`, `x.y`,
   `latest`, the description on Docker Hub from the README). The image's build cache is the one the
   CI's Docker job fills, and `cargo-chef` keeps the compiled dependencies in it, so only
   Stellwerk's own crates are compiled.

Started by hand on `main`, `release.yml` publishes the image only as `edge`, without a release: a
dry run of publishing.

Secrets: `DOCKER_PAT` (Docker Hub access token for `tristanteu`). GHCR uses the workflow's own
token.

## Changing the Syncthing version { #die-syncthing-version-andern }

The version and the SHA-256 of each platform's archive are in `crates/engine/src/pin.rs`. Renovate
(`.github/renovate.json5`) opens a pull request for every new Syncthing release; on its branch,
`syncthing-pin.yml` checks that Syncthing's release key (`.github/syncthing-release-key.asc`) signed the
release's `sha256sum.txt.asc`, fills in the checksums from it and starts CI, whose integration tests
must be green with the new version. By hand: enter the version and the checksums that
`scripts/verify-syncthing-sums.sh sha256sum.txt.asc` prints, and run `cargo test`. Syncthing's sources (`lib/config`, `lib/api`) are the reference for
everything the engine relies on.

## Documentation { #dokumentation }

```bash
pip install -r requirements-docs.txt
zensical serve                   # http://127.0.0.1:8000, reloads on changes
```

The README and this documentation are in plain English that addresses the reader as “you”; which
language goes where is in [Contributing](mitwirken.md#language). Every section heading (`##` and
below) carries a fixed anchor `{ #id }` that stays when the heading is reworded, so links from other
pages, the README, the code and outside keep working.

The images come from `bun run screenshots` or **Actions → Update screenshots**; never edit them by
hand. The same command generates `docs/social-preview.png` (1280 × 640) from
`scripts/social-preview/social-preview.html` and the dark screenshot; upload it under
**Settings → General → Social preview** when it has changed. Links between pages are relative
(`installation.md#…`); links from the README go to the published site.
