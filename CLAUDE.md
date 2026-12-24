# Hyperbox: instructions for Claude and every agent

Every agent reads this file at the start. `AGENTS.md` points here. A rule that matters to more than one task goes here; a lesson about one area goes in that area's file in `docs/agents/` (see **Lessons**). Write each rule once, without history notes.

## Name and slogan
- The product is **Hyperbox**. Write "Hyperbox" in sentences; lowercase `hyperbox` is the logo only. Domain `hyperbox.email`, app ID `email.hyperbox.Hyperbox`.
- Only these external names keep the old name: the project folder (`~/code/projects/hushbox`), the D1 database `hushbox-booking`, the site repo `daedlock/hushbox-site` and the git history. Do not add the old name anywhere else.
- The only slogan: "Hyper fast email client for the modern human, written in Rust." Use these words, unchanged, wherever a tagline goes. The platforms (Linux, macOS and Windows) go in a separate line.

## Communication
- Write to the owner (Hossam) in ASD-STE100 Simplified Technical English. Docs and ADRs use it too.
- Never do a destructive action without the owner's approval: deleting files or published artifact files, any git operation that loses work. Exception: `tools/disk_clean.py --apply` (see **Disk**).
- Ask the owner questions directly in the chat thread. Ask only for a decision that is the owner's: a new screen or component, a contract change, a real trade-off.
- Never rewrite or reset git history. Commit only on your own task branch.

## The repo
- All code, releases and the release workflow live in the public repo `daedlock/hyperbox` (`origin`). The archived `daedlock/hyperbox-dev` (remote `dev-archive`) is for reading only: never push, open a PR or add tasks there.
- The repo is public: never commit personal data (the owner's addresses, real mail, screenshots of real accounts) or secrets. Keys go in the gitignored `.env` (`.env.example`) or in GitHub Actions secrets.
- The repo holds code and what stays true with it: ADRs, `CONTEXT.md`, install and release docs, these agent docs. Specs, plans and task notes go in the PR or the Plane work item.
- Code and comments never name a task number (`HYPERBOX-N`, `HB-NNN`) or a private plan id. The task number goes in the commit message or the PR.

## Do a task
The owner starts one session (thread) per task. The session does the whole task and does not stop part-way; stop early only for a decision that is the owner's. One thread is one task: a new request, or extra work you find (a slow step, an unrelated bug, a cleanup), becomes a follow-up PR in a new thread. Name it in the report; do not start it.

1. **Start**: read `README.md` (repo map), `CONTEXT.md` (glossary), the ADRs in `docs/adr/` that the task touches (follow them, or stop and report why one is wrong), and the `docs/agents/` file of each area you touch. Open the Plane work item only when the owner names one or asks you to pick a planned task.
2. **Claim a slot**: in the project root run `git pull --ff-only`, then `python3 tools/slot.py claim <type>/<short-name>` (`<type>/hyperbox-N-<name>` for a Plane work item). Work only in the printed path. The project root stays on `main` at `origin/main`: never edit, commit, switch branches or build there. Make no other worktree.
3. **Work** with `tools/hb.py` (see **Build and test**).
4. **Test the feature**: drive the real feature in the running app (`hb.py run`, the demo) or with the real tools it uses, in the states you touched. Then run `python3 tools/hb.py gate`.
5. **Merge**: every task ends in a merged PR, a small fix too. Commit, push the branch, open the PR to `main`, and run `gh pr merge --auto --merge`. A PR that changes the UI shows screenshots of what changed, in the dark and the light theme, from the demo or a capture (never real mail): name the files in the body and add each with `gh pr edit <N> --body-file <file> --attach <png>`. CI runs the gate on the PR merged onto `main`; GitHub merges only when `ci-ok` passes (`docs/ci.md`). Do not wait for CI: watch the PR if your tools can, then end your turn. If GitHub reports a conflict, merge `origin/main` into the branch. A PR that CI sends back is still your task: read its log, fix, push. Do not merge when the work is not finished, a check failed, or a decision for the owner is open: report and wait.
6. **After the merge**: set the Plane work item to Done (if any). In the background run `python3 tools/slot.py warm` and `python3 tools/disk_clean.py --apply`.
7. **Report**: the PR link, the command that opens this version (`cd <slot> && python3 tools/hb.py run`), what to look at, and each open question. A change the owner wants after the merge is a new PR.

A review, when the change needs one, runs in the same slot (`slot.py join <branch>`). A sub-agent is only for a separate part of the work, in its own slot. To test a contributor PR in the app, use `python3 tools/pr.py <number>` (never start a PR's app another way for the owner).

## Product and design flow
- New UI (a screen, a pane, a component variant) starts as an artboard on the Hyperbox Screens canvas. The owner sees its renders and approves it before anyone builds it. No artboard: stop and ask.
- A feature that needs a spec (who, goal, steps, states: empty, error, offline, slow) gets it in the PR or the Plane work item.
- The design council runs only when the owner asks for it, for **at most 3 rounds**. Then show the owner the renders, the scores and the open points, and let the owner decide, also when a score is below the goal. More rounds, or a new count after the owner changes the design, need the owner's word. From round 2, render only the states that changed.

## Build and test
- **Machine limits**: at most 2 cargo-heavy agents at once on the machine. The gate runs cargo with low priority.
- **Slots** keep a warm `target/` (a new slot builds in about 2.5 min, a fresh worktree in over 10). `tools/slot.py list` shows them.
- **sccache** is the shared compile cache (`.cargo/config.toml`). If it is missing, run `cargo install sccache --locked`. Never stop or restart the sccache server.
- `hb.py check`: type-checks only the crates your branch changed. Search for every call site before the first check.
- `hb.py build capture` (or `app`, `bench`): builds only that binary. Never `--bins` or `--workspace`.
- **QML needs no build.** `hb.py qmltest tst_Name`, `hb.py qmltest --changed`, `hb.py capture driver.qml out.png` and `hb.py run` read QML from the source folders. A build is needed only for Rust or C++ changes.
- `hb.py test <crate> [filter]`: one crate's tests.
- `hb.py gate`: fmt, clippy, the tests of the crates you touched and their users, and the QML tests that use what changed (`docs/ci.md`). It is the same `tools/ci.py` that CI runs, on the pull request merged onto `main`; the nightly run checks everything, and a red nightly run comes first.
- A test that passes only on its retry is FLAKY: fix it, or name it in the PR. A QML speed test is `// nightly`.
- **No motion in QML tests**: they run with reduced motion and check the end state, never a frame in between (`docs/ci.md`).
- Bench and visual-regression runs happen when the owner asks. Compare a bench run with `docs/bench/README.md`; a new baseline updates it in the same PR.
- **Waiting**: run a long step in the background with a time limit, never in a `sleep` loop. After 15 minutes, check that it still makes progress (the CI runner is online, the process uses CPU, the log grows). If it does not, stop your own step and find the cause.
- Any build, test or CI step that takes more than one minute is a problem: report it to the owner.
- **Dev profile**: a debug build is the `Devel` profile (app ID `email.hyperbox.Hyperbox.Devel`, its own data, settings and keyring). Code that names the app ID, a data, config or cache folder, Qt's organization or a keyring name uses `hyperbox_core::profile`, never a literal.
- Test copies of the app run only with the demo or a scratch home. Never run one on the desktop's session bus: QML tests and captures use a private D-Bus, `hb.py run` and `pr.py` a filtered one.

## Windows on Hetzner
- For a Windows test, agents use a cloud machine, not the owner's PC: on agent-env, `hb-win up` makes a Windows Server 2025 server from the golden snapshot (about 1 minute), `ssh win-cloud` reaches it (user `hb`, PowerShell, a desktop session that signs in by itself), and `hb-win down` deletes it. `hb-win status` lists it.
- Always run `hb-win down` at the end of the task, also when the task fails. Never leave one running: it costs money each hour, and a cron job deletes any test server older than 6 hours.
- Build on agent-env (`docs/release.md` › Windows), copy with `scp`, and start GUI work in the desktop session with a scheduled task (`docs/agents/windows.md`).

## Disk
Run `python3 tools/disk_clean.py --apply` without asking at session start, after each merge, before you start builders, and when `df -h /home` shows less than 100 GB free. It never touches the main checkout, a busy worktree, uncommitted work or unmerged commits (run it without `--apply` to see the plan). Delete your own scratch files when you finish. Report what was freed.

## Design
The design lives in claude.ai artifacts on the owner's account, not in the repo:

| Artifact | URL | What |
| --- | --- | --- |
| Hyperbox UI | https://claude.ai/artifact/HW2ko1JQ9r1dq69Ue3k1vf | The design system: tokens, components (README, preview, `components/bundle.js`, `bundle.css`). |
| Hyperbox Screens | https://claude.ai/artifact/4Y1kPZ8vNh3LLCH2FPw7nL | Every screen and state as an artboard (`project/<Name>.dc.html`). The source of truth for UI. |
| Hyperbox Brand | https://claude.ai/artifact/1eg3c19M1vYbHsxLLs1JNX | The brand. Current: page "Hyperbox brand (current)" and its artboards (hand-off, the icon in use, Hyperbox on macOS); files under `project/hyperbox-brand/`. Pages marked "Deprecated" are records only. |
| Archive | https://claude.ai/artifact/MSf2DD5sCXK6A6wwRVooeU, https://claude.ai/artifact/W3mkVeKRNpUd1gYX2J9JKX, https://claude.ai/artifact/69KeN3hRSR1cVWWMv9bTgf | First screens, QML spike, early directions. Not for new work. |

- **Artboards are the source of truth.** Before you build or change UI, open its artboard and the matching design-system page, and build what they show: layout, copy, states, every theme. Name the artboard in the PR. A difference between QML and the artboard is a QML bug, unless the designer changes the artboard; never "fix" a design in QML only.
- **Read** an artifact with the Artifact tool (`read`; a file with `path`). Never guess a value.
- **Change** one: read the files you change, edit them in your scratchpad, publish to the artifact's `url` (a publish without `url` makes a new artifact). Never remove a published file without approval. Make a new artifact only when a task says so, and add it to this table.
- **Tokens and icons** that the code builds from are copies in `crates/tokens/data/` (`tokens.json`, `icons.js`). A design change updates them in the same PR, then `cargo run -p hyperbox-tokens --bin hyperbox-gen-theme` regenerates `Theme.qml` and `Icons.qml`. The color rules are the `audit` tests: `hb.py test hyperbox-tokens audit`.
- The landing page is the separate repo `daedlock/hushbox-site`.

### Design rules
- Look: Vercel/Geist monochrome, polished like Linear, dark-first, one electric-indigo accent. Radii 4/6/8/12/16. Accounts show a colored dot.
- Color: author every color in OKLCH, never rgba or hex in tokens. Text is AAA (7:1) on every surface. System theme: the palette comes from the desktop accent (docs/adr/0005).
- Design every state: hover, pressed, focus, selected, disabled, loading, empty, error. Capture every screen you touched, in both themes.
- Keyboard: full support, but no "keyboard-first" look. Shortcuts show only in tooltips, menus, the palette and the `?` sheet.
- Copy: glossary words are lowercase (account, thread, folder, draft), except proper names (Unified Inbox, Outbox). No contractions. "Hyperbox" is the subject when the app did or could not do something, never "we"; the provider by name when it did something ("Gmail asked Hyperbox to wait."); "you" only for the person's own state or step. A toast is one short sentence with no final period; an error says what happened, then the next step. No em dashes.

## Engineering rules
- Rust core, thin cxx-qt 0.10 bridge, QML UI, Cargo only. tokio + rusqlite (FTS5). New accounts use IMAP and SMTP; the Gmail API serves existing accounts. Edition 2024, rust-version 1.89. GPL-3.0-or-later.
- Clean, modular, reusable code. No dead code, no speculative options, comments only where they say why.
- **Contracts** (`crates/core/src/contract/`, docs/adr/0006) change only with the owner's approval. If one is wrong, stop and report; never work around it. A contract value that can mean two things is a bug: ask the owner to split it.
- **Think Qt/QML, not web.** The React/CSS design system is the reference only.
- **Layouts, not geometry**: RowLayout/ColumnLayout/GridLayout, anchors, padding, spacing. No hand-computed `x`, `y`, `width`, `height`, except in a modal or a case docs/adr/0003 names.
- **GPU and frame rate**: everything renders through RHI with the threaded render loop; every frame fits the display refresh (240 Hz on the dev machine: 4.17 ms). docs/adr/0002, 0004.
- **No blocking work on the GUI thread** (D-Bus, files, network, SQLite): use a thread and `cxx_qt::Threading`.
- **Platform code lives in platform modules**: a `target_os` cfg in the app crate is written only in `crates/app/src/platform/`; other code asks `platform::current()`. The lint test `crates/app/tests/platform_cfg.rs` enforces it. A system choice that QML needs goes through `Platform`, never `Qt.platform.os`.
- **Keys come from the keymap** (docs/adr/0029): never write a key in QML. A shortcut is a `KeyAction { action: "<area>.<action>" }`; a new key is a new action in `crates/keymap/src/actions.rs`. `qml_literals.rs` fails on a key written anywhere else.
- **No real accounts, passwords, tokens or mail** in code, tests or tool runs. Tests use fakes and example.com addresses.
- **Done means verified**: a merged PR, the gate, and what you saw in the running app. A check that did not run is not ticked.

### Builder self-check
Reviews found each of these once.
- Every failure maps to the contract kind that says what the app does (`Auth`, `Offline`, `Server` retry, `Rejected` never retry, `CursorExpired` full sync). A retried permanent error is a bug. Batches stop at the first error.
- Untrusted input (mail bytes, server JSON, user queries) never panics and never reaches SQL, headers or FTS syntax unescaped. A fuzz-style test exists.
- Network clients: rustls only, no redirects to other hosts, no URLs, tokens or ids in error text. Every client has a rate limiter; check the provider's current quota page first (`crates/gmail/src/quota.rs`).
- Mail heuristics get tests for both sides: real personal mail is not caught (list posts rewritten for DMARC, Proton headers), real machine mail is.
- Code that deletes or moves mail gets a test of its worst interrupted case: cut off mid-way, offline, restarted, with an old cursor.
- Each new test can fail: break the code once and see it fail. Undo the break with the reverse edit, never `git checkout -- <file>`.
- A screen that uses a kit component handles each of its signals, and a QML test clicks each control the screen wires and checks the result.

## Tasks (Plane)
- Tasks live in the owner's private, self-hosted Plane: workspace `hyperbox`, project Hyperbox (`HYPERBOX`). The public repo has no task issues. The `plane` skill describes the API.
- Access: `~/.config/plane/env` (`PLANE_BASE_URL`, `PLANE_WORKSPACE`, `PLANE_API_KEY`); never print the key. Look up a work item with `GET .../workspaces/$PLANE_WORKSPACE/issues/HYPERBOX-N/`. The limit is 60 requests per minute: batch reads, retry after a 429. Old items keep their `HB-NNN` in the title.
- Do not make a work item for an ad-hoc task asked for in chat: the PR holds it.
- When a task has a work item, keep it current at each step: In Progress when you start; a comment with the PR link, with each problem or plan change, and with each open decision (then Blocked); Done with a last comment (what changed, what you checked, what is open). Notes go in comments. Write a description only from a read that succeeded and is not empty.
- A PR names its task as `HYPERBOX-N`, and says nothing private.

## Lessons
Read the file for each area you touch before you start. When you learn a lesson that will save another agent time, add it to the right file in your PR (short: the rule, then the reason).

| File | Area |
| --- | --- |
| `docs/agents/qml.md` | QML layouts, bindings, lists, popups, animations, scrolling, Settings, garbage collector |
| `docs/agents/qml-tests-and-captures.md` | QML tests, StepDriver, captures |
| `docs/agents/build.md` | sccache, cxx-qt, Qt upgrades, new QML files |
| `docs/agents/app-lifecycle.md` | Start, quit, D-Bus, desktop identity, the store on start, window chrome |
| `docs/agents/mail-rendering.md` | litehtml mail pages, the reader, PDF, rich text in the composer |
| `docs/agents/memory.md` | Measuring and reducing memory |
| `docs/agents/macos.md` | The Mac mini, macOS builds, Objective-C++, macOS checks |
| `docs/agents/windows.md` | The Windows cross build, the VM, the title bar |
