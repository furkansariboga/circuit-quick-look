#!/usr/bin/env python3
"""Checks the installed extension in the system's Quick Look.

With CIR_SELF_TEST: zoom, move and reset. Without: that the picture stays still.

usage: verify_quicklook.py <quicklook-host> <file> <directory for pictures>

Needs an installed build with CIR_DIAGNOSTICS. Reads the extension's log
messages, so it needs no permission for screen recording or accessibility.
"""
import base64
import json
import os
import re
import subprocess
import sys
import time

host, path, output = sys.argv[1:]
predicate = 'subsystem == "io.github.furkansariboga.CircuitQuickLook"'
start = time.strftime("%Y-%m-%d %H:%M:%S")
result = subprocess.run([host, path, "9"], capture_output=True, text=True, timeout=60)
print(result.stdout, end="")
time.sleep(1)
lines = subprocess.run(["/usr/bin/log", "show", "--start", start, "--style", "compact", "--predicate", predicate],
                       capture_output=True, text=True).stdout.splitlines()

states, images, steps = {}, {}, []
for line in lines:
    if m := re.search(r"\] state (\d+) (\{.*\})", line):
        states[int(m[1])] = json.loads(m[2])
    elif m := re.search(r"\] image (\d+) (\d+) (\S+)", line):
        images.setdefault(int(m[1]), {})[int(m[2])] = m[3]
    elif m := re.search(r"\] step (\S+) (\{.*\})", line):
        steps.append((m[1].replace("_", " "), json.loads(m[2])))
    elif "preview]" in line:
        print(line[line.index("preview]") + 9:])
os.makedirs(output, exist_ok=True)
name = os.path.basename(path).replace(".", "-")
for n, chunks in images.items():
    if sorted(chunks) == list(range(len(chunks))):
        with open(f"{output}/{name}-{n}.jpg", "wb") as f:
            f.write(base64.b64decode("".join(chunks[i] for i in sorted(chunks))))


def change(a, b):
    if abs(b["magnification"] - 1) < 1e-6 and abs(a["magnification"] - 1) > 1e-3:
        return "reset"
    if abs(a["scale"] / b["scale"] - 1) > 0.001:
        return "zoomed"
    return "moved" if abs(a["x"] - b["x"]) + abs(a["y"] - b["y"]) > 0.01 else "nothing"


frames = [states[n] for n in sorted(states)]
starts = sum("Preparing a preview" in line for line in lines)
if not frames:
    sys.exit("FAIL the extension did not run")
print(f"{len(frames)} frames, opened {starts} time(s), {frames[-1]}")
if not steps:
    # Pictures were taken 0.8, 3 and 6 seconds after opening.
    ok = len(frames) == 3 and starts == 1 and all(state == frames[0] for state in frames)
    pictures = {"".join(images[n][i] for i in sorted(images[n])) for n in images}
    ok = ok and len(pictures) == 1
    print(f"{'ok  ' if ok else 'FAIL'} still: {len(pictures)} different pictures")
    sys.exit(0 if ok else 1)
ok = len(steps) == 6
last = frames[0]
for what, state in steps:
    got = change(last, state)
    last = state
    good = what.startswith(got)
    ok = ok and good
    print(f"{'ok  ' if good else 'FAIL'} {what}: {got}")
sys.exit(0 if ok else 1)
