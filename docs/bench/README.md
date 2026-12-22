# Bench baselines

The latest measured numbers for speed and memory, on Linux and macOS. Compare a new run against these
before you merge a change to lists, the reader, the render path, caches or threads. A new run that is
the new baseline replaces the table here, in the same PR, with its date and build.

## The real window at start, Linux (2026-12-21)

`tools/bench.py` and `tools/soak.py` load the mail shell alone (`bench.qml` makes an AppShell). What
Main adds around it (the rail, the calendar page, Settings) was in no number here until this date.
`tools/mem/window.py` measures the release app with the demo mail, in a headless Weston on the GPU
(NVIDIA GeForce RTX 4090 Laptop GPU), a minute after start, and fails above its limit (336 MB):

| The window at start, PSS in MB | Total | Anonymous |
| --- | ---: | ---: |
| The calendar page made 1.5 s after the mail, before the lighter kit parts | 345 | 238 |
| The same with the lighter kit parts (shipped, 2026-12-22) | 302 to 312 | 186 |
| The calendar page made at the first visit (tried, not kept) | 247 | 143 |

- **The hidden calendar page is 95 MB.** Made after the mail for a first visit that shows at once, it
  holds 10,934 of the window's 14,065 items (the month grid 7,879, the mini month 1,664). Made at the
  first visit, the wait showed, so the page is made after the mail again (owner, 2026-12-21). The
  way to both is a lighter page: the month grid has about 190 items per day. `crates/app/tests/capture/ItemTree.qml` prints the items of each part of the
  window; `tools/qml_objects.py --by file` counts the QML objects that each file declares (at start:
  86,000 or more with the calendar page, 34,900 without).
- **Lighter kit parts: 52 MB less anonymous memory at start** (84,353 to 53,071 QML objects). A Button, an Icon, the
  focus rings and the month's "+N more" make their hidden parts (icons, spinner, tooltip, shapes,
  rings) only when they show. What is left to take: the mini month (3,500 objects) and a font
  metrics object in each Label (about 1,500).
- **Settings holds about 100 MB after its first open** (not fixed yet). It makes every section at
  once (46,900 QML objects, 42,400 with the lighter kit parts) and is kept when it closes: in the capture tool, 271 MB at start, 371 MB
  with Settings open, 374 MB after it closed. The fix is to make a section at its first visit.
- **A first run holds about 50 MB more.** The GPU driver compiles every shader and keeps its cache by
  the program's path, so the first run of a build in a new worktree is cold: the soak's start was
  407 MB cold and 348 to 357 MB warm for the same code, and the cold run fails its limits. Run a
  measurement twice in a new worktree (`window.py` does).
  On a busy machine its short first run may not fill the cache: 50 MB more anonymous memory than the last run means that, so run it again.
- **Huge pages: no gain shown.** On a system with `transparent_hugepage` set to `always`, an app that
  ran for six hours had 184 MB of its 369 MB heap in huge pages. With khugepaged made to scan at once
  (`scan_sleep_millisecs` 100, `pages_to_scan` 65536), the window at start had 172 MB of huge pages
  and the same PSS (350 MB) as with `MADV_NOHUGEPAGE` on the heap (32 MB of huge pages, 350 MB). The
  12-minute soak under the same scan: 348 / 393 / 389 MB (start / peak / rest) with the request,
  356 / 406 / 404 MB without, one run each, and two runs of one build differ by about 10 MB. Huge
  pages cost memory only where the heap has holes that a trim gave back; these runs have few. Not
  shipped.

### Another Rust client on the same mail

Flectar Mail 0.1.0-beta.1 (Slint and Blitz; its release AppImage, in a home, bus and keyring of its
own) on the soak's server and mail (1 account, 1,500 messages), window 1600 × 1000, PSS of the process
tree: start a minute after launch, then the next thread every 3 s for 80 threads, then 2 minutes of
rest. Hyperbox: the soak (`--accounts 1 --messages 1500 --minutes 12`), warm.

| PSS in MB (anonymous) | Start | Peak | Rest |
| --- | ---: | ---: | ---: |
| Hyperbox, the mail shell (GPU) | 348 to 357 (238) | 393 to 403 | 389 to 402 (271) |
| Flectar Mail, its GPU renderer (`FLECTAR_RENDERER=gpu`, Vulkan) | 248 (98) | 346 | 335 (170) |
| Flectar Mail, its default CPU renderer | 107 (21) | 179 | 139 (46) |

Its default draws on the CPU and never loads the GPU driver: that is about 200 MB of the difference.
It used about 0.2 s of one core for each thread it opened (17 s for 80, against 21 s with the GPU
renderer). With both on the GPU, Hyperbox's mail shell holds about 100 MB more at start and 55 to 65 MB
more at rest. Of Hyperbox's
207 MB of live heap at the peak (heaptrack), QML bindings, contexts and types are 74 MB, Qt Quick
items 34 MB, QML's compiled code 34 MB, and all Rust code less than 10 MB.

## Baseline and limits, Linux (2026-12-09)

The baseline that `tools/bench.py --compare` checks against: [2026-12-09-linux-baseline.json](2026-12-09-linux-baseline.json).
Build: release, `main` at 2bcfa2ca (litehtml pages, two malloc arenas). Every scenario, on a copy of a real
store (3,233 threads loaded), in a headless Weston on the GPU (`--headless`: NVIDIA GeForce RTX 5080,
OpenGL, threaded render loop, 60 Hz, budget 16.67 ms), window 1600 × 1000. The machine was not idle (a
game ran on the desktop for some of the runs). The file is the worst value of each compared measure over
three runs (`--merge`); a fourth run and an earlier one pass `--compare` against it.

Memory, PSS of the process tree (one process), MB, with the main process's anonymous PSS:

| Point | Total | Anonymous |
| --- | ---: | ---: |
| Start (the list has loaded) | 391 | 266 |
| Peak | 669 | 526 |
| Rest (after `read`, 80 threads, and 2 min of `rest`) | 617 | 474 |

The five runs of the day: start 390 to 391, peak 640 to 669, rest 599 to 617. Rest is 50 MB above the
start of `read` (566), and nothing comes back during the 2 minutes of rest: the growth is kept, not cache
that goes. On 2026-12-06 the same bench had 515 MB after 80 reads; it now has about 605 MB.

Per scenario: frames, p99 ms, missed frames, latency median / p95 ms, memory start / peak / end MB.

| Scenario | Frames | p99 | Missed | Latency | Memory |
| --- | ---: | ---: | ---: | --- | --- |
| idle | 121 | 17.97 | 0 |  | 391 / 391 / 391 |
| scroll | 301 | 18.97 | 0 |  | 391 / 404 / 404 |
| scroll-comfortable | 302 | 18.24 | 1 |  | 406 / 407 / 407 |
| density | 184 | 35.44 | 2 |  | 407 / 411 / 411 |
| flick | 271 | 18.4 | 0 |  | 411 / 412 / 412 |
| jump | 180 | 32.79 | 2 |  | 413 / 416 / 416 |
| open-thread | 245 | 33.94 | 7 |  | 416 / 479 / 479 |
| expand-message | 241 | 18.29 | 0 |  | 492 / 522 / 522 |
| open-html | 242 | 18.15 | 1 |  | 522 / 527 / 527 |
| scroll-html | 241 | 17.92 | 0 |  | 484 / 484 / 484 |
| resize | 172 | 71.36 | 44 |  | 484 / 484 / 484 |
| resize-pane | 181 | 18.57 | 0 |  | 490 / 492 / 492 |
| resize-list | 181 | 18.16 | 0 |  | 492 / 493 / 493 |
| tooltip | 181 | 19.17 | 0 |  | 493 / 493 / 493 |
| skeleton | 260 | 56.49 | 4 |  | 493 / 495 / 493 |
| theme | 192 | 42.9 | 9 |  | 493 / 509 / 509 |
| open-all | 372 | 33.8 | 15 | 33.73 / 50.86 | 509 / 566 / 566 |
| read | 7215 | 18.79 | 15 | 17.32 / 34.03 | 566 / 650 / 618 |
| rest | 7201 | 17.95 | 0 |  | 618 / 618 / 616 |
| reader-scroll | 246 | 20.6 | 2 | 100.64 / 100.64 | 616 / 617 / 617 |
| compact-open | 92 | 23.05 | 0 |  | 617 / 617 / 617 |
| swipe-back | 360 | 18.43 | 2 |  | 617 / 617 / 617 |
| page-back | 361 | 18.07 | 0 |  | 617 / 617 / 617 |
| compact-close | 91 | 18.29 | 0 |  | 617 / 617 / 617 |
| history-swipe | 361 | 18.75 | 0 |  | 617 / 669 / 669 |
| archive | 244 | 33.6 | 3 | 34.99 / 51.46 | 669 / 669 / 630 |
| calendar-open | 92 | 22.61 | 0 |  | 631 / 631 / 631 |
| calendar-swipe | 361 | 19.79 | 1 |  | 631 / 631 / 631 |
| calendar-wheel | 241 | 18.07 | 0 |  | 631 / 631 / 630 |
| calendar-month | 96 | 54.88 | 4 |  | 630 / 631 / 631 |
| calendar-month-swipe | 375 | 34.5 | 19 |  | 631 / 640 / 637 |

### The limits of --compare

`tools/bench.py --compare <baseline.json>` exits with code 1 and prints one `FAIL` line per measure when:

- the p99 frame interval of a scenario is more than 10% above the baseline and more than one refresh
  interval (16.67 ms at 60 Hz) above it;
- the missed frames of a scenario are more than 10% and more than 5 frames above the baseline;
- the latency (median or p95) of a scenario is more than 10% and more than 2 ms above the baseline;
- memory at start, peak or rest is above the baseline by more than 5% or 25 MB, whichever is larger.

The floors are the noise of runs of the same build: a short scenario has 90 to 370 frames, so one late
frame moves its p99 by a refresh interval and its missed count by a few frames. A run of the same `main`
passes; a run that keeps 2 MB on each of the 80 reads (160 MB) fails at peak and rest. A scenario that is
not in the run, or a run on another GPU, display or store, prints a `note:` line.

## Soak, Linux (2026-12-09)

The bench measures minutes on a store copy, offline. The soak measures hours of use with sync over the
network: `tools/soak.py` (one command, below). Raw data of the run here:
[2026-12-09-linux-soak-30min.json](2026-12-09-linux-soak-30min.json).

What it runs:

- A Dovecot in Docker on 127.0.0.1 with TLS (a certificate made for the run, in a tmpfs). It has 2
  accounts with 1,500 made-up messages each (example.com addresses; a third of them HTML with 1 to 3
  inline images; some replies; Inbox, Archive and Sent), over the last 60 days.
- The release `hyperbox-bench` in a headless Weston on the GPU, on a private D-Bus with a GNOME keyring
  of its own, with an empty data folder. It adds the accounts as the setup screen does
  (`AccountSetup.save`; the run's certificate is trusted by fingerprint, as for a server on this computer)
  and syncs them. The owner's profile, keyring and session bus are not used. The only app change: the
  bench syncs when `HYPERBOX_BENCH_SYNC=1` (it stays offline otherwise).
- The bench's `soak` scenario, a 6-minute cycle until the end: read (the next thread every 3 s, 2 min),
  search (a word, open two results, 30 s), switch (the Unified Inbox and each account's Inbox, Archive,
  Sent, Trash and Spam, 30 s), rest (no input and no forced frames, 3 min).
- During the run, 3 new messages per minute arrive in the Inboxes over IMAP, and every third delivery
  marks an older message read on the server.
- Memory: the PSS of the process tree every minute and at each phase's start; the main process's
  anonymous memory by class (glibc main heap, thread arenas, other) every 5 minutes.

The 30-minute run (build: this branch on `main` at 2bcfa2ca, release; the machine was not idle):

| Point | Total MB | Main anonymous MB |
| --- | ---: | ---: |
| Start (the first rows show, 443) | 355 | 222 |
| 1 min | 372 | 239 |
| 2 min | 378 | 245 |
| End of the first rest (6 min) | 393 | 267 |
| Peak (21 min) | 402 | 274 |
| Rest level, end of the run | 390 | 272 |

The glibc main heap went from 150 MB to 170 MB in the first cycle, then to 173 MB at 17 min, and stayed
there; the thread arenas from 24 to 39 MB. After the first cycle the total stayed between 390 and 402 MB.
The flat line passed: rest level 397 MB at 12 min, 390 MB at 30 min (-5.8% per hour). 93 new messages
arrived during the run.

So this soak does not show the owner's 1 GB after hours. The growth that the owner sees is not in sync
of small new mail, reading the same kind of made-up mail, search or mailbox changes. What the soak does
not have yet: real mail (large HTML, many different senders and pictures), the start sync of a large
real account (thousands of messages with bodies), and the parts of `Main.qml` that the bench does not
load (sidebar rail, notifications, tray, compose). The next memory steps look there, with this soak and
the bench as the measure.

Break-check: the same soak with a deliberate leak of 512 KB per opened thread (12 minutes) failed with
`FAIL flat line: +58.4% per hour > 5.0%`; the leak was then removed.

### The limits of the soak

`tools/soak.py` exits with code 1 and prints one `FAIL` line per limit (the `LIMITS` table in the script):

| Limit | Linux | Linux, `--maildir` (real mail) | macOS |
| --- | ---: | ---: | --- |
| Start, MB of the process tree | 400 | 500 | not measured yet |
| Peak, MB | 450 | 540 | not measured yet |
| Rest level at the end, MB | 440 | 520 | not measured yet |
| Flat line, growth of the rest level | 5% per hour | 5% per hour | 5% per hour |

The MB limits are the 30-minute run plus about 10%. The `--maildir` limits are for the real mail of the
dev machine's store copy (2026-12-09, 6 accounts, first sync from a new Dovecot): the 25-minute run with
the app's trims at idle plus about 8% (see "Give memory back" below). Without the trims its rest is above
540 MB, and the rest limit fails. The flat line compares two rest levels: the median of
the samples in the last rest phase that ends in the first half of the run, and the same for the last rest
phase of the run. For the 2-hour run that is "less than 5% growth from hour 1 to hour 2". A shorter run
scales the growth to an hour (linear): a 30-minute run compares levels about 18 minutes apart, so it is
about three times as sensitive to noise. Use a short run to try a change, the 2-hour run to judge.

macOS is not supported yet: the bench would keep the test password in the login Keychain, beside the
installed app's items. It needs a keychain of its own for the run first.

### How to run it

- The 2-hour soak (about 2 h 5 min: a release build if needed, about 30 s to seed the server, 2 h of
  soak), solo, with Docker, Weston and GNOME Keyring installed:
  `python3 tools/soak.py --label <name>`
- A short try: `python3 tools/soak.py --minutes 30 --label <name>`.
- It writes `target/bench/<name>.soak.json` and `.soak.md` (every sample with a bar, the phases with
  the list rows and the sync status, the anonymous split). Check a saved run again with
  `python3 tools/soak.py --report target/bench/<name>.soak.json`.
- Options: `--accounts`, `--messages` (per account), `--deliver` (messages per minute), `--every`
  (sample s), `--anon-every` (split s), `--desktop` (show the window on the desktop), `--trim`
  (malloc_trim(0) near the end of each rest, with the memory before and after), `--maildir <dir>`
  (serve real mail from a store copy, `tools/mem/export_maildir.py`), `--wrap <cmd>` (run the bench
  under heaptrack).

## Where the heap goes, Linux (2026-12-09)

The owner's release reaches 1 GB and more after hours, and was at 531 MB 1 minute and 654 MB 2 minutes
after a start with real accounts. The made-up soak above stays near 400 MB. This section finds which
setup grows like the owner's app, what of the growth is holes in the heap and what is live data, and
who holds the live data. Build: release, this branch on 2bcfa2ca; headless Weston on the GPU (NVIDIA
RTX 5080, 60 Hz); PSS of the process tree in MB. The tools: `tools/soak.py --trim --maildir --wrap`,
`tools/mem/trimhook.c`, `trimsplit.py`, `heapclass.py`, `export_maildir.py` (see `tools/mem/README.md`).
Real mail was used on this computer only (a store copy of 9,427 messages, 198 MB of HTML, 6 accounts,
served by a local Dovecot); no mail, sender or subject is in this repo.

### Which setup grows

| Setup | 1 min | 2 min | 5 min | 12 min | Peak | malloc in use at 6 / 12 min |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Made-up soak (2 × 1,500 messages), 13 min | 356 | 355 | 375 | 379 | 383 | 180 / 178 |
| Bench `read,rest` on the store copy, offline (no sync) | 519 | 530 | rest 529 | | 530 | 286 at rest |
| Full app (`Main.qml`) on the store copy, offline, idle, 8 min | 422 | 423 | 423 | | 430 | 258 |
| **Real-mail soak, first sync from a new Dovecot (run 1, 25 min)** | 446 | **534** | **608** | 644 | 715 (707 at rest, 24 min) | 283 / 375 |
| **Real-mail soak, first sync from a new Dovecot (run 4, 13 min)** | 492 | **561** | **598** | 616 | 616 | 278 / 362 |
| Real-mail soak, Dovecot with its index from an earlier run (run 2, 19 min) | 393 | 401 | 495 | 505 | 515 | 232 / 241 |
| The same, with 12 busy CPU cores beside it (run 3, 13 min) | 362 | 398 | 422 | 426 | 461 | 227 / 238 |

The setup that grows like the owner's app is **real mail with its first sync from a server that answers
slowly**: Dovecot building its index for the first time, as a remote server does. Both runs with a new
Dovecot reached 530 to 560 MB at 2 minutes and 600 MB at 5 minutes, and their live data grew by 85 to
90 MB between the first and the second rest (283 to 375, 278 to 362 MB). With a warm server the same mail
stays near 400 to 500 MB and its live data grows by 10 MB in the same time. Made-up mail, the offline
bench and the full app with no sync never reach it. Machine load did not cause it (run 3). The full app
offline adds about 30 MB to the bench (the rail, the sidebar, the tray, notifications) and nothing that
grows. The Gmail API path (the owner's largest account) was not run: the soak serves IMAP only.

### Holes or live data: malloc_trim(0)

`--trim` calls malloc_trim(0) in the process 20 s before the end of each rest (a thread of its own,
`trimhook.c`) and reads glibc's counters before and after:

| Setup, when | Trim ms | PSS before / after | Main heap | Thread arena | malloc in use | malloc free |
| --- | ---: | --- | --- | --- | ---: | ---: |
| Made-up soak, 6 min | 0 | 383 / 379 | 192 / 189 | 14 / 13 | 180 | 29 |
| Made-up soak, 12 min | 1 | 379 / 374 | 195 / 192 | 14 / 13 | 178 | 33 |
| Bench on the store copy, after 2 min of reading and 2 min of rest | 5 | 529 / 453 | 247 / 244 | 127 / 54 | 286 | 89 |
| Full app, idle, 3 min | 0 | 423 / 422 | 180 / 180 | 77 / 77 | 258 | 2 |
| Real-mail soak, new Dovecot (run 1), 6 min | 4 | 607 / 532 | 261 / 250 | 140 / 76 | 283 | 119 |
| The same, 12 min | 2 | 644 / 622 | 280 / 257 | 153 / 153 | 375 | 60 |
| The same, 18 min | 3 | 681 / 648 | 284 / 251 | 187 / 187 | 400 | 72 |
| The same, 24 min | 2 | 715 / 687 | 277 / 249 | 202 / 202 | 417 | 64 |
| Real-mail soak, new Dovecot (run 4), 6 min | 5 | 598 / 521 | 241 / 234 | 149 / 80 | 278 | 113 |
| The same, 12 min | 2 | 616 / 599 | 249 / 234 | 161 / 159 | 362 | 50 |

- What a trim gives back: 20 to 75 MB (5 to 13% of the PSS) after reading real mail, almost nothing at
  start or with made-up mail. Most of it comes from the thread arena (the sync, layout and image
  threads), and the first trim after the first sync gives the most. glibc counts 50 to 120 MB free, but a
  trim can only give back whole free pages.
- What stays is live data, and it grows: 283, 375, 400, 417 MB in use at the four rests of run 1.
  The growth is not holes, so trimming alone cannot keep the app flat.
- A trim takes 0 to 5 ms with a 400 to 600 MB heap (the thread waits for the arena locks, so the GUI
  thread can wait as long if it allocates at that moment).

Telegram Desktop (a Qt app) removed jemalloc in June 2025 and uses glibc with `mallopt(M_ARENA_MAX, 1)` at
start and `malloc_trim(0)` on `QAbstractEventDispatcher::aboutToBlock` at most once per 10 s ("To prevent
excessive memory usage looking like memory leak"). Here that would give back the 20 to 75 MB of holes
after each burst of work, for at most 5 ms each 10 s on the GUI thread. It is worth doing (Hyperbox
already keeps 2 arenas, `memory.rs`), but it is not enough: the live data has to stop growing first.

### Who holds the live data (heaptrack)

heaptrack recorded the bench in the reproducing soak (new Dovecot) and in a warm run; the process was
stopped with SIGKILL just after the second rest's trim (12.5 min), so its leaked memory is the live data
at rest. Also the full app, offline and idle (2.5 min). MB of live C heap
(`tools/mem/heapclass.py`; heaptrack counts the bytes asked for, glibc's "in use" adds headers,
rounding and heaptrack's own tables):

| Owner | Real-mail soak, new Dovecot, at rest | The same, at the peak | Real-mail soak, warm Dovecot, at rest | Full app, offline, idle |
| --- | ---: | ---: | ---: | ---: |
| NVIDIA driver, its own thread, no symbols (`libnvidia-eglcore`) | **84** | 2 | 2 | 2 |
| NVIDIA driver under Qt's GL and RHI calls | 19 | 20 | 15 | 15 |
| NVIDIA driver, shader pipelines (`ensurePipelineState`) | 1 | 1 | 1 | 52 |
| litehtml documents of the mail pages | 20 | **107** | 20 | 25 |
| Decoded images (`QImageReader` in `HtmlContainer`, pixmaps) | 14 | **79** | 14 | 5 |
| QML types, bindings and contexts | 57 | 64 | 57 | 65 |
| QML compiled code and engine | 30 | 29 | 30 | 24 |
| Qt Quick items | 26 | 30 | 26 | 30 |
| Qt Quick scene graph | 15 | 17 | 12 | 11 |
| Qt text and glyphs | 13 | 15 | 7 | 8 |
| QML JavaScript heap (its malloc part; the rest is mmap) | 9 | 9 | 8 | 8 |
| SQLite page cache | 24 | 23 | 22 | 15 |
| FreeType and HarfBuzz (fonts) | 19 | 20 | 9 | 6 |
| zlib streams (IMAP COMPRESS, one per connection) | 7 | 7 | 7 | 0 |
| Hyperbox Rust crates (sync, store, IMAP, MIME), all together | < 1 | < 1 | < 1 | < 1 |
| Everything else (Wayland, ICU, fontconfig, small unnamed) | 14 | 23 | 14 | 10 |
| **Total live** | **353** | **444** | **244** | **273** |

What this says:

- The QML user interface is the largest steady owner: types, bindings, compiled code, items, scene
  graph, text and the JavaScript heap together are 140 to 160 MB in every setup, also at idle.
- Reading real mail during the first sync makes a peak of 107 MB of litehtml documents and 79 MB of
  decoded images (444 MB live at the peak). The documents and images go after it, but then the NVIDIA
  driver's own thread holds 84 MB that it did not hold at the peak (2,697 blocks of about 32 KB,
  allocated on the driver's thread, so no Qt frame shows who asked for them; most likely what the driver
  keeps of the textures of the page images, or of their deletion). In the warm run it holds 2 MB.
- The full app and the bench on a store copy also keep 52 MB of driver memory from the first shader
  pipelines in a 1.5 to 2.5 minute recording; the 12-minute soak recordings do not have it. The next PR
  checks if it stays.
- The Rust side (sync batches, the store's caches, IMAP buffers) holds almost nothing at rest: its
  allocations are short, and they leave holes in the thread arena (see the trims), not live data.
- macOS (installed release on the Mac mini, real accounts, 1 h 28 min after start): footprint 282 MB
  (peak 307 MB), 201 MB live in 1.06 M malloc blocks, 11% fragmentation (24 MB), IOSurface 14 MB, IOAccelerator
  7 MB, the QML JavaScript heap 20 MB, 0.1% CPU. The Mac's allocator gives memory back by itself; the Linux
  problem is glibc's holes plus the growth above.

### The CPU at idle

The release used 5 to 6% of one core at idle in the headless Weston at 60 Hz: 5% on `QSGRenderThread`,
0.3% on the GUI thread. The window drew every frame (57.5 frames per second). The cause is the sync
spinner in the list footer (`SyncActivity`, a kit `Spinner` with a `RotationAnimator`): while any
account reports `syncing` or a folder page is pending, it turns, and an animator makes the threaded
render loop draw the whole window at the display's refresh rate. With the spinner hidden, the same window
drew 1.5 frames per second. On the owner's 240 Hz display that is four times the frames, which fits the
11 to 15% seen right after a start, while the start sync runs. Offline (`HYPERBOX_OFFLINE=1`) the accounts
stay at "Preparing to sync" for good, so there the spinner never stops.

### Fixes for the next two PRs, ranked by MB

Cache limits (part 2):

1. Mail pages: bound the litehtml documents and decoded images that pages keep or prepare, by bytes
   (107 + 79 MB at the peak while reading during a sync). Drop a page's decoded image data once its
   texture is made, and make image textures at the size they show.
2. Find what the NVIDIA driver's thread keeps (84 MB after the peak): check that textures of pages that
   went are deleted, and test the driver's threaded optimization (`__GL_THREADED_OPTIMIZATIONS=0`).
3. QML objects (140 to 160 MB): make pages and parts only when they first show (Settings makes all its
   pages at once), and check the delegate counts of the lists and the message stack.
4. SQLite page cache (15 to 24 MB): a `cache_size` limit per read connection.
5. Fonts (9 to 19 MB of FreeType and HarfBuzz caches after real mail): a limit on the glyph and shaping
   caches, if Qt allows it.
6. zlib streams (7 MB): one per IMAP connection; close idle connections' streams.
7. The 52 MB of shader pipeline memory at start: check if it stays after the first minutes.

Give back (part 3):

1. Telegram's model: `malloc_trim(0)` when the GUI thread goes idle (`aboutToBlock`), at most once per
   10 s, and after a burst (the first sync ends, the reader closes). 20 to 75 MB back each time, 0 to 5 ms.
2. `M_ARENA_MAX` 1 in place of 2: the thread arena holds most of the holes; test it against the frame
   times and the open latency, as the arena limit was tested.
3. Not an allocator change first: mimalloc held more than glibc in the 2026-12-05 test, and the Mac's
   allocator, which gives back by itself, still holds 200 MB live. The live growth is the problem.

Also (not memory): stop the sync spinner from driving full-rate frames (show a still icon or a slower
motion while a sync runs, or turn it with a timer at a low rate), and end the offline "Preparing to sync"
state.

## Cache limits, Linux (2026-12-09)

The second memory step: limits for the caches that the heap owners above showed. The same reproducing
soak as above (`tools/soak.py --minutes 13 --trim --maildir <export>`: real mail, first sync from a new
Dovecot), the same machine and build type (release, headless Weston, 60 Hz).

What changed, and what each gave (live C heap at rest, heaptrack, 12.5 min; before: the table above):

| Cache | Limit | Before | After |
| --- | --- | ---: | ---: |
| Image textures of pages that went (`MailDocument`) | Deleted with the page. `releaseResources` never ran for a page deleted in its window, so every card's and shelf page's textures stayed in the GPU driver | 84 (NVIDIA's own thread) | < 1 |
| Parsed litehtml documents | Only a page that shows keeps its document; a page on the shelf or in a closed card keeps its drawing and textures, and the layout thread parses its document again when it shows (no new layout, no visible change) | 20 | 0.3 |
| Decoded images of all pages | `DECODED_IMAGES_BUDGET`, 32 MiB; above it the least recently shown page drops its decoded images, once their textures exist | 14 | 13 |
| SQLite page cache | `SMALL_READ_CACHE_KIB`, 2 MiB, for the two shared read connections and the calendar writer; the engine and the list keep `CACHE_KIB` (8 MiB). SQLite sizes one cache for all connections by the sum: 22 MiB in place of 40 | 24 | 6 |
| **Total live at rest** | | **353** | **236** |

The soak, PSS of the process tree in MB (before: run 4 above, the same settings):

| Point | Before (run 4) | After |
| --- | ---: | ---: |
| 1 min | 492 | 485 |
| 2 min | 561 | 549 |
| First rest, before / after the trim (6 min) | 598 / 521 | 558 / 468 |
| Second rest, before / after the trim (12 min) | 616 / 599 | 584 / 476 |
| Peak | 616 | 585 |
| malloc in use at the first / second rest | 278 / 362 | **234 / 232** |
| malloc free at the first / second rest | 113 / 50 | 131 / 154 |

The live data no longer grows from rest to rest (234, then 232 MB; before 278, then 362). What still
grows between rests is free memory inside the heap (131, then 154 MB): a trim gives back 90 to 110 MB of it
now, in 5 to 6 ms. That is for the next step (give back: `malloc_trim` at idle, the arena count).

The peak while reading during the first sync is almost the same (heaptrack: 89 MB of litehtml documents
and 78 MB of decoded images at the peak, before 107 and 79). Those are the pages that show, and one large
image in the layout thread: the decoder holds the image at its full size and at its drawn size at the
same moment (32 + 32 MB for one picture). Not changed here.

`tools/bench.py --headless --compare docs/bench/2026-12-09-linux-baseline.json --only <its scenarios>`
passed: start 368 MB (baseline 391), peak 628 (669), rest 577 (617); no frame-time or latency limit failed
(reader-scroll latency 83 ms, baseline 101). At that time the full scenario list ended with `soak`, which
runs until its own end; since the next step the default list leaves out `soak` and `background`.

Not changed, with the reason:

- Fonts (FreeType and HarfBuzz, 21 MB) and Qt's glyph caches (14 MB): Qt's own caches, with no limit to
  set from the app; the pages share Qt's font engines.
- zlib streams (7 MB): one per open IMAP connection, and the connections stay open to sync.
- QML objects (about 140 MB): no cheap item; Settings makes its pages at once, which is a larger change.
- The pixmap cache (avatars): the avatars load at their shown size (`sourceSize`), and Qt's own cache of
  unused pixmaps is small.

The Maildir export must be writable by the container's user (`chmod -R a+rwX <export>`): without it,
Dovecot cannot write its index, the app stays at "Waiting for the server", and the run measures nothing.

## Give memory back, Linux and macOS (2026-12-09)

The third memory step. After the cache limits, the live heap at rest was flat, but the free memory inside
glibc's heap grew from rest to rest, and a trim gave back 90 to 110 MB. What the app does now
(`crates/app/src/memory.rs`, `crates/app/cpp/memory.cpp`):

- **A trim at idle** (Linux, glibc): `malloc_trim(0)` at most once per 10 s, and soon after a burst (a
  sync that ends, the reader that closes, the app that goes to the background), never twice in a
  second. It runs only at a real idle moment: each time the GUI thread goes to sleep with a trim due,
  a 5 s timer starts, and the trim runs when the GUI thread used at most 5% of a core in that time
  (it was 1 s: a quiet second between two scrolls is no pause, and the trim's 0 to 6 ms and the cold
  heap landed in the next scroll).
  A count of wakes cannot tell idle: the sync spinner (a render thread animator) wakes the GUI thread
  on each frame, and with a gate of 10 wakes per second no trim ran in the soak's rests.
- **Two arenas** (`M_ARENA_MAX`). One arena held only 2 to 7 MB less, and the GUI and render threads
  then wait on one heap lock while the list scrolls (the first release with one arena felt less snappy,
  owner 2026-12-09).
- **In the background**: when every window was hidden (hidden, minimized or not exposed) for 5 min (a
  window on another workspace is not exposed on Wayland; at 30 s the release ran every few minutes of
  the owner's day and the app came back cold), every
  mail page whose textures exist drops its decoded images, the pages on the reader's shelf go (the next
  open makes them again), Qt's pixmap cache goes, and each window releases its cached graphics
  resources; then a trim. The page on show keeps its document and drawing, so nothing changes when the
  window comes back.
- **macOS**: the same release on the system's memory pressure (a `DISPATCH_SOURCE_TYPE_MEMORYPRESSURE`
  source on the main queue, warning and critical), then `malloc_zone_pressure_relief(NULL, 0)`. macOS
  malloc gives memory back by itself, so there is no trim at idle; the background release after 30 s
  works the same way as on Linux.

The real-mail soak (`tools/soak.py --minutes 25 --trim --maildir <export>`, a new export for each run,
so the first sync always comes from a Dovecot with no index; PSS of the process tree, MB). A rest is the
median of the rest phase's samples; "trim" is the soak's own `malloc_trim(0)` near the end of the rest,
which now finds almost nothing to give back:

| Point | Before (cache limits, 13 min) | Two arenas, trims at idle | **One arena, trims at idle** |
| --- | ---: | ---: | ---: |
| 1 min / 2 min | 485 / 549 | 449 / 464 | 443 / 458 |
| First rest (3 to 6 min), soak's trim before / after | 558 / 468 | 470; 473 / 468 | 468; 472 / 467 |
| Second rest (9 to 12 min) | 584 / 476 | 475; 473 / 473 | 475; 475 / 475 |
| Third rest (15 to 18 min) | | 480; 484 / 479 | 477; 480 / 476 |
| Fourth rest (21 to 24 min) | | 481; 482 / 482 | 475; 478 / 474 |
| Peak | 585 | 500 | 495 |
| End (25 min) | | 478 | 475 |
| malloc in use at each rest | 234, 232 | 234, 232, 232, 237 | 234, 233, 233, 232 |
| malloc free at each rest (most of it already given back) | 131, 154 | 122, 147, 147, 142 | 100, 119, 119, 120 |
| Flat line (25 min run, three times as sensitive as 2 h) | | +7.9% per hour | -0.8% per hour |
| The app's trims: count, median ms, max ms | | 219, 1.1, 4.8 | 219, 0.9, 5.4 |

The rest level is now 25 to 34 MB above the 1-minute value, where before it was 73 and 99 MB above it,
and it no longer climbs from rest to rest. One arena held 2 to 7 MB less than two at each
rest and was flatter, with the same bench frame times, so it stays. The same soak with the trim
disabled (break-check, 13 min) had rests of 527 and 562 MB and failed the rest limit (562 > 520), the
peak limit and the flat line.

A second run of the same export (Dovecot's index then warm, as for a server the app knows) is lower all
the way: start 360, 2 min 389, rest 427, peak 435. Make a new export before each run you compare.

Allocators (jemalloc, mimalloc for the whole process): not tried. The live data is flat (malloc in use
232 to 237 MB at every rest), and after the trims the soak's own trim gives back 0 to 5 MB, so another
allocator could win only on the fragmentation of live data. mimalloc held more than glibc at the peak on
2026-12-05, and Telegram Desktop went back from jemalloc to glibc with this trim model in 2025.

The bench (`tools/bench.py --headless --data <store copy> --compare docs/bench/2026-12-09-linux-baseline.json
--only <its scenarios>`, one arena, trims at idle): **within the limits**. Memory start 349 MB (baseline
391), peak 570 (669), rest 486 (617). The bench draws every frame (a FrameAnimation), and its `rest`
scenario still uses less than 5% of the GUI thread, so trims ran there during 60 Hz frames: `rest` had 0
missed frames, p99 18.53 ms (baseline 17.95) and a longest interval of 23.7 ms; memory went from 552 to
486 MB in it. `read` had 4 missed frames (baseline 15), open latency 17.15 / 33.92 ms (17.32 / 34.03).

The window hidden (the bench's `background` scenario after `read`, `--only read,background`): the trims
of the first 10 s in the background gave back 32 MB (485 to 453 MB); the release at 30 s gave 1 MB more
here (after `read` the bench's shelf holds little), and the next sample, with the window back, 6 MB more.

The default bench list now leaves out `soak` and `background`; ask for them with `--only`.

## Frame times, Linux (2026-12-01)

`tools/bench.py --data <store copy>` on the real display. Build: release, Qt WebEngine mail pages (before
docs/adr/0022). The scenarios outside the reader (list, density, tooltip, theme) still apply; the reader rows
(`open-html`, `scroll-html`, `open-all`, `reader-scroll`) are from the old page engine. Raw data:
[2026-12-01-linux-frames.json](2026-12-01-linux-frames.json).

NVIDIA GeForce RTX 5080, OpenGL, threaded render loop, 240 Hz (budget 4.17 ms), Hyprland, window
1600 × 1000, 10,000 rows, a copy of a real store (3,090 threads).

Intervals between presented frames in ms. Missed: intervals over 1.5 refresh intervals. Cost: CPU ms per
frame (median / p99 / max). Latency: ms from the action to the first frame that shows its result
(median / max (count)).

| Scenario | Frames | FPS | Median | p95 | p99 | Max | Missed | GUI cost | Render cost | GUI stall | Latency |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- | ---: | --- |
| idle | 481 | 240.0 | 4.16 | 4.36 | 4.52 | 6.19 | 0 | 0 / 0 / 0 | 0 / 0 / 0 | 6.18 | |
| scroll | 1346 | 240.0 | 4.08 | 6.76 | 15.46 | 74.5 | 72 | 0 / 8 / 52 | 0 / 1 / 1 | 74.41 | |
| scroll-comfortable | 1229 | 241.5 | 4.16 | 4.87 | 7.49 | 15.49 | 17 | 0 / 2 / 11 | 0 / 1 / 2 | 12.69 | |
| density | 852 | 279.2 | 4.15 | 4.43 | 5.88 | 18.16 | 6 | 0 / 0 / 6 | 0 / 0 / 2 | 18.16 | |
| flick | 1084 | 237.3 | 4.17 | 4.85 | 6.51 | 28.12 | 13 | 0 / 0 / 3 | 0 / 0 / 2 | 28.16 | |
| jump | 923 | 234.6 | 4.14 | 8.82 | 30.52 | 176.52 | 59 | 0 / 13 / 23 | 0 / 2 / 3 | 176.49 | |
| open-thread | 1090 | 240.5 | 4.15 | 6.3 | 21.65 | 46.11 | 55 | 0 / 6 / 12 | 0 / 2 / 9 | 46.11 | |
| expand-message | 962 | 239.0 | 4.17 | 4.49 | 5.79 | 14.39 | 8 | 0 / 0 / 0 | 0 / 0 / 2 | 14.35 | |
| open-html | 989 | 237.0 | 4.17 | 4.71 | 9.04 | 26.64 | 23 | 0 / 1 / 6 | 0 / 1 / 2 | 26.01 | |
| scroll-html | 962 | 240.0 | 4.16 | 4.35 | 5.17 | 10.27 | 5 | 0 / 0 / 0 | 0 / 0 / 0 | 10.25 | |
| resize-list | 799 | 239.4 | 0.41 | 8.93 | 11.42 | 313.73 | 334 | 3 / 7 / 308 | 0 / 2 / 3 | 313.64 | |
| tooltip | 722 | 239.7 | 4.17 | 4.42 | 5.57 | 9.72 | 2 | 0 / 0 / 1 | 0 / 0 / 1 | 9.71 | |
| skeleton | 1590 | 250.9 | 4.03 | 8.06 | 14.36 | 575.49 | 92 | 0 / 10 / 19 | 0 / 1 / 2 | 568.2 | |
| theme | 786 | 208.0 | 4.13 | 9.76 | 34.41 | 158.6 | 73 | 0 / 4 / 36 | 0 / 7 / 24 | 122.71 | |
| open-all | 1217 | 188.5 | 0.06 | 26.11 | 66.78 | 175.4 | 251 | 0 / 51 / 57 | 0 / 8 / 42 | 143.97 | 43.97 / 175.32 (46) |
| reader-scroll | 996 | 233.6 | 4.16 | 7.0 | 16.95 | 89.2 | 56 | 0 / 9 / 22 | 0 / 4 / 23 | 107.54 | 215.78 / 215.78 (1) |
| archive | 1053 | 241.9 | 4.15 | 4.86 | 12.34 | 30.99 | 39 | 0 / 7 / 26 | 0 / 1 / 3 | 35.29 | 25.86 / 34.99 (9) |

## Reading with litehtml pages, Linux (2026-12-06)

Release bench `read,rest` (80 opened threads, 1.5 s each, then rest) on the same store copy, headless
Weston on the GPU, solo. Build: litehtml pages (docs/adr/0022, PR #155).

| Measure | Value |
| --- | --- |
| Frames over 33 ms while reading (7,200 frames) | 23, worst 70 ms |
| Open latency, click to first frame | p50 17 ms, p90 34 ms, max 52 ms |
| Layout per mail, in the layout thread | average 23 ms, max 407 ms (a 128k-character newsletter) |

## Memory history (for the record)

Every earlier memory number in one table, in MB. Linux: PSS of the whole process tree; the main process's
anonymous PSS in brackets where it was measured. macOS: footprint. Bench runs are `read,rest` on a copy of
the store (80 threads opened at 1.5 s each, then rest): start is about 15 s after launch, peak the highest
sample, rest the last sample (245 s). The client comparison served the same store copy to Geary and
Thunderbird from a local Dovecot, on a nested KWin. Experiments of 2026-12-05 changed one thing against the
Qt WebEngine build of that day; they were not merged unless the note says so.

| Date | What | Where | Start | Peak | Rest |
| --- | --- | --- | ---: | ---: | ---: |
| 2026-12-05 | Geary | nested KWin | 320 | 387 | 382 |
| 2026-12-05 | Thunderbird | nested KWin | 474 | 643 | 585 |
| 2026-12-05 | Hyperbox debug, Qt WebEngine pages | nested KWin | 789 | 1021 | |
| 2026-12-05 | Hyperbox release, Qt WebEngine pages | nested KWin | 784 | 1000 | 958 |
| 2026-12-05 | release, before the arena limit | headless Weston | 773 (368) | 988 | 984 (549) |
| 2026-12-05 | release, before the arena limit, again | headless Weston | 759 (360) | 972 | 972 (539) |
| 2026-12-05 | release, two malloc arenas (merged, PR #152) | headless Weston | 712 (327) | 888 | 840 (464) |
| 2026-12-05 | release, two arenas, not solo | headless Weston | 624 (331) | 826 | 814 (507) |
| 2026-12-05 | release, another run | headless Weston | 832 (363) | 996 | 996 (497) |
| 2026-12-05 | release, renderer process limit 2 | headless Weston | 672 (356) | 1112 | 1019 (533) |
| 2026-12-05 | release, another run | headless Weston | 766 (366) | 1008 | 970 (534) |
| 2026-12-05 | debug, no mail pages at all | headless Weston | 557 (310) | 625 | 625 (372) |
| 2026-12-05 | debug, mail pages | headless Weston | 790 (365) | 994 | 988 (535) |
| 2026-12-05 | debug, base URL per page | headless Weston | 847 (387) | 1085 | 1070 (574) |
| 2026-12-05 | debug, `history.clear()` | headless Weston | 754 (368) | 922 | 922 (532) |
| 2026-12-05 | debug, mimalloc v2 | headless Weston | 835 (421) | 1042 | 933 (473) |
| 2026-12-05 | debug, page pool: no change | headless Weston | 797 (368) | 1009 | 1009 (540) |
| 2026-12-05 | debug, page pool: no prepared pages | headless Weston | 637 (403) | 836 | 818 (550) |
| 2026-12-05 | debug, page pool: no kept pages | headless Weston | 713 (408) | 976 | 892 (567) |
| 2026-12-05 | debug, page pool: 2 far pages | headless Weston | 666 (365) | 991 | 991 (530) |
| 2026-12-05 | debug, page pool: all three cuts | headless Weston | 710 (350) | 907 | 872 (494) |
| 2026-12-05 | debug, reused web views (4 variants) | headless Weston | 1006 to 1131 | 1879 to 1931 | 1668 to 1820 (185 s) |
| 2026-12-05 | one web view, 80 mails, one shared base URL | headless Weston | 512 | 1462 | 1462 (125 s) |
| 2026-12-05 | one web view, 80 mails, a base URL per mail | headless Weston | 326 | 354 | 354 (125 s) |
| 2026-12-05 | macOS release, Qt WebEngine pages, page pool cuts | Mac mini | 524 | 1626 | 1625 |
| 2026-12-05 | macOS release, base URL per page | Mac mini | 822 | 2473 | 2425 |
| 2026-12-05 | macOS release, reused web views | Mac mini | 1160 | 3617 | 2779 |
| 2026-12-06 | Hyperbox release, litehtml pages (PR #155) | headless Weston | 402 (289) | 515 (372) at 185 s | |
| 2026-12-06 | installed 0.1.25, Linux, 39 min of daily use | Hyprland | | 1030 RSS | 757 |
| 2026-12-06 | installed 0.1.25, macOS, 22 min of daily use | Mac mini | | 352 | 317 |
| 2026-12-09 | installed release, Linux, 1 and 2 min after start | Hyprland | 531 | 654 at 2 min | |
| 2026-12-09 | **baseline**, release bench, all scenarios (see above) | headless Weston | 391 (266) | 669 (526) | 617 (474) |
| 2026-12-09 | release soak, 30 min, 2 accounts syncing from a local IMAP server (see above) | headless Weston | 355 (222) | 402 (274) | 390 (272) |
| 2026-12-09 | release soak, real mail, first sync from a new Dovecot, 25 min (see "Where the heap goes") | headless Weston | 446 at 1 min | 715 | 707 |
| 2026-12-09 | the same, warm Dovecot, 19 min | headless Weston | 393 at 1 min | 515 | 508 |
| 2026-12-09 | full app, store copy, offline, idle, 8 min | headless Weston | 421 | 430 | 430 |
| 2026-12-09 | installed release, macOS, 1 h 28 min after start | Mac mini | | 307 | 282 |

Where the litehtml build's memory was at start (406 MB, heaptrack and smaps, 2026-12-06): C heap 193 MB
(117 MB live: QML and Qt Quick about 65, SQLite 13, NVIDIA EGL 10, litehtml 4), the NVIDIA driver about
35 MB, the binary 39 MB, the QML JavaScript heap 13 MB.

The installed 0.1.25 of 2026-12-06 in detail (normal use on real accounts, so the two platforms do not
compare directly): Linux glibc main heap about 250 MB and one thread arena about 320 MB, mapped files
104 MB, other anonymous 35 MB; macOS 214 MB live in 1.11 M malloc blocks (14% fragmentation), IOSurface
20 MB, IOAccelerator 10 MB, QML JavaScript 19 MB. The installed release of 2026-12-09 had a glibc main
heap of 268 MB at 2 min.

## How to measure again

- Make a store copy outside the repo, consistent while the app runs:
  `sqlite3 ~/.hyperbox/mail.sqlite ".backup <copy>/mail.sqlite"`. Never commit it.
- Check a change against the baseline (about 7 minutes; solo, with nothing else on the GPU or CPU):
  `python3 tools/bench.py --headless --data <copy> --label <name> --compare docs/bench/2026-12-09-linux-baseline.json`.
  It writes `target/bench/<name>.md` and `.json`, prints the table and then the `FAIL` and `note:` lines.
- Compare a saved run again with no new run: `python3 tools/bench.py --compare <baseline.json> --report target/bench/<name>.json`.
- Make a new baseline: three runs of the same build, then
  `python3 tools/bench.py --merge target/bench/a.json target/bench/b.json target/bench/c.json --out docs/bench/<date>-linux-baseline.json`.
  A change that is meant to use more memory or to cost frames replaces the baseline in the same PR, with the reason.
- On the real display, leave out `--headless` (the refresh then comes from hyprctl); the numbers do not
  compare with a headless baseline.
- macOS: run the same command in a terminal of the GUI session, with no `--headless`; memory is the
  footprint, and the refresh comes from the idle frames. There is no macOS baseline yet.
- Hours of use with sync: the soak (see "Soak, Linux").
- Memory of any running client, and where it is: `tools/mem/README.md`.
