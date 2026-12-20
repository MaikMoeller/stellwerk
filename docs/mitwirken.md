# Contributing { #mitwirken }

**You don't have to write code.** Reporting bugs, fixing the docs and testing new versions helps just as much. An [issue](#issues-schreiben) is enough.

Before every push, run the same checks as the CI; the commands are in the skill [`checks`](https://github.com/Speicherstadt/stellwerk/blob/main/.agents/skills/checks/SKILL.md). Whatever was skipped goes into the pull request's description.

- One pull request, one topic; it carries only its own commits.
- **Tidying up is part of it (Boy Scout rule):** what you notice in the files you touch while working, such as a flaky test, a function that is too long or dead code, is improved in the same pull request and listed in the description under “Aufgeräumt” (tidied up). Behavior doesn't change, and the tests show it; a flaky test is fixed at its cause, not weakened. Nothing beyond the files you touch.
- **Tests for what changes.** A bug fix starts with a failing test (if the cause is unclear, skill `fehler-eingrenzen`). The expected value comes from a source independent of the code, such as an example from the standard or a case worked out by hand; a test that computes it the same way as the code can never fail.
- **The docs in `docs/`** that describe the behavior, in the same pull request, short and written for people; steps for agents belong in a skill, the internals of a script in its comments. The README, when a feature users see is added, changes or goes away.
- **Changes to the look** come with screenshots before and after in the description; take the “before” images before the first change.
- **Which tests:** unit tests for pure functions such as the reconciler and the derivation of the desired state, integration tests in `crates/*/tests` against the pinned Syncthing, Vitest for UI logic, Playwright in `e2e/` for what someone does in the UI.
- **Images in `docs/`** after a change to the look: they follow with the next release; for the pull request **Actions → Update screenshots → Run workflow**, then look at the new images.
- **UI texts** come from `web/messages/de.json` and `en.json` (Paraglide, German is the base language); a new key goes into both. Singular and plural are separate keys (`…_one`/`…_other`), picked with `byCount`. The inlang plugin is loaded from `node_modules`, not from a CDN.
- **UI and server:** `web/` talks to the server only through `web/src/api/types.ts` (Zod schemas mirroring `crates/zentrale/src/api`); both change together. The demo data in `web/src/demo/` (for `bun run dev:demo`, E2E tests and screenshots) follows along.

## Language { #language }

The documentation (`docs/` and the README) is in English. Issues, commits, pull requests, code comments and the skills stay in German; identifiers are English. The app is in German and English.

## Taking on a task { #etwas-uebernehmen }

If you want to help build, pick a task from the [board](https://github.com/orgs/Speicherstadt/projects/9):

1. **Pick:** a card from “Geplant” (planned), preferably near the top, because the order is the priority. Issues labeled `einstieg` are good first issues. A proposal without an issue gets an issue first.
2. **Take it on:** comment a line `/übernehmen` in the issue, ideally with a short plan below it. The workflow “Übernehmen” assigns the issue to you, moves the card to “In Arbeit” (in progress) and confirms it in the issue; you don't need write access for that. It declines with a reason if the issue is already taken, has no card yet or is already done.
3. **Follow-up and giving it back:** if for 14 days there is neither a pull request with `Refs` or `Umgesetzt` nor a comment from you, the workflow asks in the issue; if nothing comes for seven more days, it removes the assignment and the card goes back to “Geplant”. If you want to stop, comment `/freigeben`.
4. **Build:** as described below, with `Umgesetzt #…` in the description and, before “Ready for review”, with the [self-review](#beitraege-annehmen).

## Branches, titles and commits { #branches }

- **Branch:** if you have write access, create the branch in the repository; everyone else uses their fork. Nobody pushes directly to `main`, except to repair a red `main` ([Who merges what](#wer-mergt-was)). Before every push, check that the branch's pull request is still open; if it was merged, start again from `origin/main` with a new pull request. Force-push to your own branch after a merge only with `--force-with-lease`.
- **Draft:** a pull request stays a draft while work on it continues. Collect commits and push them together; the whole organization shares the runners.
- **Title:** `Area: what changes (#issue)`, in German, e.g. “Export: PDF mit Lesezeichen (#104)”; the number only if there is an issue, and every one from `Umgesetzt #…` belongs in it. The area is one to three words, capitalized, without a period at the end. Pull requests are merged by **squash**; the title becomes the commit on `main`.
- **Description:** on squash it becomes the message of the commit on `main` (repository setting: “Default to pull request title and description”). So it matches the current state until the merge: if a push changes what the pull request does or how it was checked, the description changes with it. It describes the result, not the way there.
- **Sections of the description**, where they apply: `## Aufgeräumt` (Boy Scout rule), `## Neue Abhängigkeiten` (new dependencies; per package: what for, why your own code isn't enough, license, how many packages it brings along), `## Für das Release` (what someone has to know or do when updating).
- **Issues in the description:** `Umgesetzt #…` (implemented) when the pull request completes the issue, otherwise `Refs #…`. Several as a list: `Umgesetzt #12, #13`. Never `Closes` or `Fixes`: GitHub would close the issue at the merge, but users only get it with the release.
- **Commits in the pull request:** preferably in the style of [Conventional Commits](https://www.conventionalcommits.org/de/), in German (a recommendation, not checked).

### From issue to release { #vom-issue-zum-release }

The board moves the card forward, never back: issue assigned or pull request with `Refs`/`Umgesetzt` opened → “In Arbeit”; merged with `Umgesetzt` → “Im nächsten Release” (in the next release); a final version (not a release candidate) closes the issue with a link to the release → “Erledigt” (done). What the automation doesn't see is handled by the skill `board-pflegen`.

## With AI tools { #ki-werkzeuge }

Working with AI agents is explicitly fine, with any tool. For transparency it is marked: in the commit with `Co-Authored-By: <tool or model> <address>`, in the description with a line like `🤖 Generated with <tool>`. Whoever submits the pull request stays responsible for its content.

The rules for agents are in [`AGENTS.md`](https://github.com/Speicherstadt/stellwerk/blob/main/AGENTS.md), the steps for recurring tasks in the skills under `.agents/skills/`. Most of them come from the [Werkbank](https://github.com/Speicherstadt/werkbank) and are the same in every project; changes to them belong there.

## Automatic checks of the rules { #automatische-pruefungen }

The workflow “PR-Regeln” from the Werkbank checks every pull request, drafts included, and writes the result as one comment that changes with every push. It is configured in `.github/werkbank.json`.

| Rule | Effect |
| --- | --- |
| Title `Area: what changes`, `(#issue)` for every issue from `Umgesetzt` | Error |
| Issues with `Umgesetzt #…` or `Refs #…`, not `Closes` or `Fixes` | Error |
| New dependency in a `package.json` | Note; an error without a reason under `## Neue Abhängigkeiten` |
| Skills: description at most 320 characters, body at most 1,500 words, every file under `references/` mentioned; `AGENTS.md` names every skill | Error |
| Code without a change in `docs/`, `fix` commit without a test | Note |
| Function over the limit new or grown, old large file grows noticeably, docs page too long | Note |
| Sensitive paths (`heikel`): merge only after the maintainer's “OK” | Note |
| Pull request from outside: bring the self-review and an independent review | Note |
| CI (`ci.yml`): `cargo fmt`, `cargo clippy -D warnings` (also a function over 80 lines, `clippy.toml`), tests, web checks, E2E, `bun checks` (files over 400 lines, UI texts in code, cycles between modules, `let` outside tests, every page of the router in the axe test) | Error |

Before the push, `bun <werkbank>/werkzeug/pr-regeln/pruefen.ts --titel "…" --beschreibung <file>` reports the same in under a second (skill `beitrag`).

### When a check fails { #wenn-eine-pruefung-anschlaegt }

For the title, issue references and dependencies, the message itself says what to do. A new function, or one that grew over the limit, is split before the merge; a reason in the description isn't enough there. For the other notes (code without docs, fix without test, large file, long page): fix it, or the reason is in the description.

## Writing issues { #issues-schreiben }

An issue covers one topic and fits on one or two screens. Questions belong in the Discussions, confirmed bugs and concrete requests in issues; they go onto the board. Larger plans and issues from agents are structured as **Anlass** (occasion), **Stand** (current state, checked on the current `main`, with links), **Vorschlag** (proposal, with limits), **Akzeptanzkriterien** (acceptance criteria, three to six checkable items as `- [ ]`) and **Bezug** (related issues, sources). Agents only open issues when told to; the steps are in the skill `issue-schreiben`.

Labels: the type (`fehler` bug, `wunsch` request, `frage` question, `technik` technical, `doku` docs) and `einstieg` for small, self-contained tasks.

## Accepting contributions { #beitraege-annehmen }

Before a pull request goes into [review](#review), no matter who wrote it, someone who didn't write it answers four questions, each with evidence (place in the diff, sentence from the source, rule):

1. **Do we want this?** It fits the project, has an issue (otherwise the maintainer decides first), and the benefit outweighs the lasting burden of every setting, dependency and special case.
2. **Built from the sources and correct?** Every detail decided by a source (standard, format, reference implementation) is in a comment with its source. Whoever checks reads the source themselves and works through a typical case and an edge case against the tests.
3. **The simplest and best solution?** Every part of the diff serves an acceptance criterion or is tidying up; no abstraction with a single user, no setting just in case. If a rework replaces a path, the old one goes, unless a named reason speaks against it. This only counts as a finding with a concretely named better way.
4. **Following our rules?** This page and the project's conventions.

**Self-review:** contributors answer the four questions themselves before “Ready for review” (skill `beitrag-pruefen`), in a fresh agent or through someone else, and post the result as a comment. After that they also bring the independent review. For contributors without write access, we review once both are there. The skill `prs-abarbeiten` works through all open pull requests one after the other.

## Review { #review }

Every pull request with code gets an independent **TDD review** before the merge (skill `tdd-review`), every one with Markdown a **docs review** (skill `doku-pruefen`); with both, both run side by side.

1. **Independent:** whoever wrote the code doesn't review it. An agent that helped write it starts a new one without this history.
2. **Only with a red test:** only a test that fails on the pull request's state is a finding. Style and names aren't.
3. **Red → green:** test and fix as separate commits on the pull request's branch. No weakening of tests, no rewriting of contributors' commits.
4. **Green:** targeted locally, the full suite in the CI. Restart a job only for a recognized infrastructure failure, at most once.

### Rounds { #runden }

One; a second only if the first brought fixes to the code. At most four, and more only after a serious finding.

### Docs review { #doku-pruefung }

There is no red test for Markdown: a finding needs a quote and the evidence against it (code, source, another place). The review checks that it is correct, short and that every rule is stated in only one place.

### Who merges what { #wer-mergt-was }

| Change | Merged |
| --- | --- |
| Everything after review with green CI | by squash, by the maintainer or, with their consent, by a collaborator |
| Sensitive (`heikel` in `.github/werkbank.json`) | only after the maintainer's “OK” on a short summary with source |
| Without an issue, fundamental decision, rejection | the maintainer decides first |
| Release | only after the maintainer's explicit “OK” (skill `release`) |
| Repair of a red `main` | directly on `main`, by the maintainer or on their instruction: only what makes the check green again, no test weakened |
| Red CI caused by the pull request, code without TDD review, Markdown without docs review | not at all |
