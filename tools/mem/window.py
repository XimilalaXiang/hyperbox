#!/usr/bin/env python3
"""The memory of the real window at start: the release app with the demo mail, in a headless Weston
on the GPU, after a minute with no input. `tools/bench.py` and `tools/soak.py` load the mail shell
alone; only this measures what Main adds around it (the rail, the pages it makes at start).

    python3 tools/mem/window.py                  build, run, print the memory, check the limit
    python3 tools/mem/window.py --wait 20,60,150 other sample times (s after start)

Prints one line per sample: the PSS of the process (MB), its anonymous and file parts, and the
anonymous memory in huge pages. Exits with code 1 when the last sample is over LIMIT_MB. About
two minutes after the build.

The app runs twice in one new home folder: the first run only fills the GPU driver's shader cache
(a first run compiles every shader and holds about 50 MB more), the second is measured. It runs on
a private D-Bus with HYPERBOX_OFFLINE=1: the owner's profile, keyring and session bus are never
used, and nothing goes on the network.
"""
import argparse
import os
import pathlib
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
sys.path.insert(0, str(ROOT / 'tools/mem'))
import bench  # noqa: E402
import memtree  # noqa: E402

APP = ROOT / 'target' / 'release' / 'hyperbox'
# The window at start, a minute in, with the calendar page it makes after the mail (2026-12-22:
# 311 MB), with the bench's margin (5% or 25 MB).
LIMIT_MB = 336


def app_pid(root):
    for pid in memtree.tree(root):
        try:
            if pathlib.Path(f'/proc/{pid}/exe').resolve() == APP:
                return pid
        except OSError:
            pass
    return None


def huge_mb(pid):
    with open(f'/proc/{pid}/smaps') as smaps:
        return sum(int(line.split()[1]) for line in smaps if line.startswith('AnonHugePages')) // 1024


def run(home, socket, times):
    """Starts the app, yields (seconds, sample) at each of `times`, then ends it."""
    env = dict(os.environ, HOME=str(home), TMPDIR=str(home), HYPERBOX_OFFLINE='1',
               WAYLAND_DISPLAY=socket, QT_QPA_PLATFORM='wayland',
               **{f'XDG_{name}_HOME': str(home / name.lower()) for name in ('DATA', 'CONFIG', 'STATE', 'CACHE')})
    proc = subprocess.Popen([*bench.PRIVATE_BUS, str(APP), '--demo'], env=env, start_new_session=True,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    started = time.monotonic()
    try:
        for seconds in times:
            time.sleep(max(0.0, started + seconds - time.monotonic()))
            pid = app_pid(proc.pid)
            if pid is None:
                sys.exit('window: the app is not running')
            yield seconds, pid, memtree.sample(pid)['main']
    finally:
        os.killpg(proc.pid, signal.SIGTERM)
        proc.wait(timeout=10)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--wait', default='20,60', help='sample times in seconds after start (default 20,60)')
    args = ap.parse_args()
    if bench.MACOS:
        sys.exit('window: Linux only (macOS: `footprint` on the running app)')
    times = sorted(int(t) for t in args.wait.split(','))
    subprocess.run(['cargo', 'build', '-q', '--release', '-p', 'hyperbox', '--bin', 'hyperbox'], cwd=ROOT, check=True)
    home = pathlib.Path(tempfile.mkdtemp(prefix='hyperbox-window-'))
    last = None
    try:
        with bench.Headless() as headless:
            for _ in run(home, headless.socket, [10]):
                pass
            for seconds, pid, main_ in run(home, headless.socket, times):
                last = main_['pss']
                print(f"window: {seconds:4d} s  {main_['pss']:4.0f} MB  (anonymous {main_['pss_anon']:.0f}, "
                      f"files {main_['pss_file']:.0f}, in huge pages {huge_mb(pid)})", flush=True)
    finally:
        shutil.rmtree(home, ignore_errors=True)
    if last > LIMIT_MB:
        print(f'FAIL window memory: {last:.0f} MB > {LIMIT_MB} MB')
        sys.exit(1)


if __name__ == '__main__':
    main()
