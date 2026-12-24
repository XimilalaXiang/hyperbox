#!/usr/bin/env python3
"""Writes AppImage update information into the runtimes that vpk puts in front of an AppImage.

Usage: update-info.py <update information> <runtime>...

AppImage managers and AppImageUpdate read it from the runtime's ELF section `.upd_info`, which is
empty in vpk's runtimes. vpk has no option for it, so the build writes it before `vpk pack`: the
AppImage and the update package then hold the same bytes, and an AppImage that updated itself
keeps the information. Safe to run again with the same text.
"""

import re
import subprocess
import sys


def section(runtime):
    """The offset and the size of `.upd_info` in the file."""
    table = subprocess.run(
        ["readelf", "--section-headers", "--wide", runtime],
        check=True, capture_output=True, text=True,
    ).stdout
    found = re.search(r"\s\.upd_info\s+PROGBITS\s+\S+\s+([0-9a-f]+)\s+([0-9a-f]+)\s", table)
    if not found:
        sys.exit(f"{runtime}: no .upd_info section")
    return int(found[1], 16), int(found[2], 16)


def write(runtime, info):
    offset, size = section(runtime)
    if len(info) >= size:
        sys.exit(f"{runtime}: the update information is longer than .upd_info ({size} bytes)")
    with open(runtime, "r+b") as f:
        f.seek(offset)
        present = f.read(size).rstrip(b"\0")
        if present not in (b"", info):
            sys.exit(f"{runtime}: .upd_info already holds {present!r}")
        f.seek(offset)
        f.write(info)


for path in sys.argv[2:]:
    write(path, sys.argv[1].encode())
