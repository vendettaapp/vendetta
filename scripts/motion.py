#!/usr/bin/env python3
"""Looks for glitches in a recording of the screen: python3 scripts/motion.py VIDEO [--sheets FOLDER]

Splits the recording into the times when something moves, and reports in each:
  back    something went away and returned to where it was, such as a row that collapses and comes back
  jump    a large part changed from one frame to the next, with nothing before or after it
  stall   it stood still in the middle of moving

It can't know what was meant. A sheet of frames beside each finding shows what happened, and a person decides. Record at
60 frames a second, and keep fingers still for a second between steps. Needs ffmpeg, numpy and Pillow.
"""
import argparse, json, pathlib, subprocess, sys
import numpy as np
from PIL import Image, ImageDraw

RATE, WIDTH, TILE = 60, 180, 6
SAME = 6         # Two tiles this alike, of 255, look the same.
QUIET = 0.004    # Less than this part of the screen changing is rest: clocks, spinners, the compression.
LARGE = 0.06     # A finding has to cover this part of the screen.
REST = 9         # Frames without movement that end one.

def read(video):
    size = json.loads(subprocess.check_output(["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:stream_side_data=rotation", "-of", "json", video]))["streams"][0]
    w, h = size["width"], size["height"]
    if any(abs(s.get("rotation", 0)) == 90 for s in size.get("side_data_list", [])): w, h = h, w
    height = round(WIDTH * h / w / TILE) * TILE
    raw = subprocess.run(["ffmpeg", "-v", "error", "-i", video, "-vf", f"fps={RATE},scale={WIDTH}:{height}:flags=area", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], stdout=subprocess.PIPE, check=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, height, WIDTH, 3)

def tiles(frames):
    n, h, w, _ = frames.shape
    # The clock and the battery are at the top.
    small = frames.astype(np.float32).reshape(n, h // TILE, TILE, w // TILE, TILE, 3).mean((2, 4))
    return small[:, round(h // TILE * 0.06):]

def share(a, b): return float((np.abs(a - b).max(-1) > SAME).mean())

def movements(t):
    moving = np.array([0.0] + [share(t[i - 1], t[i]) for i in range(1, len(t))])
    found, start, still = [], None, 0
    for i, m in enumerate(moving):
        if m > QUIET:
            start, still = i if start is None else start, 0
        elif start is not None:
            still += 1
            if still >= REST:
                found.append((start, i - still))
                start = None
    if start is not None: found.append((start, len(t) - 1))
    return moving, found

def look(t):
    moving, parts = movements(t)
    findings = []
    for start, end in parts:
        before, after = t[start - 1], t[end]
        inside = t[start:end + 1]
        # Away and back: tiles that end as they began, but were something else for a while.
        returned = np.abs(before - after).max(-1) <= SAME
        away = np.abs(inside - before).max(-1) > 4 * SAME
        gone = (away & returned).mean((1, 2))
        if gone.max() > LARGE: findings.append(("back", start, end, float(gone.max())))
        if end - start <= 1 and moving[start:end + 1].max() > LARGE: findings.append(("jump", start, end, float(moving[start:end + 1].max())))
        run = 0
        for i in range(start, end + 1):
            run = run + 1 if moving[i] <= QUIET / 4 else 0
            # Only in the thick of it: the end of a movement is slow on purpose.
            if run == 4 and moving[max(start, i - 7):i - 3].max() > LARGE and moving[i + 1:i + 5].max(initial=0) > LARGE: findings.append(("stall", i - 3, i, float(moving[i + 1:i + 5].max())))
    # The same, but it rested in between.
    for (a, b), (c, d) in zip(parts, parts[1:]):
        if c - b > RATE * 0.75: continue
        first, middle, last = t[a - 1], t[b], t[d]
        returned = (np.abs(first - last).max(-1) <= SAME) & (np.abs(first - middle).max(-1) > 4 * SAME)
        if returned.mean() > LARGE: findings.append(("back", a, d, float(returned.mean())))
    return parts, sorted(findings, key=lambda f: f[1])

def sheet(frames, start, end, path):
    first, last = max(0, start - 3), min(len(frames) - 1, end + 6)
    picked = np.unique(np.linspace(first, last, 24).round().astype(int))
    h = frames.shape[1]
    out = Image.new("RGB", (12 * (WIDTH + 4), -(-len(picked) // 12) * (h + 16)))
    draw = ImageDraw.Draw(out)
    for n, i in enumerate(picked):
        x, y = n % 12 * (WIDTH + 4), n // 12 * (h + 16)
        out.paste(Image.fromarray(frames[i]), (x, y + 14))
        draw.text((x + 2, y + 1), f"{i / RATE:.2f} s", fill="white")
    out.save(path)

def main():
    options = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    options.add_argument("video"); options.add_argument("--sheets", type=pathlib.Path)
    given = options.parse_args()
    frames = read(given.video)
    parts, findings = look(tiles(frames))
    print(f"{given.video}: {len(frames) / RATE:.1f} s, {len(parts)} movements, {len(findings)} to look at")
    for n, (kind, start, end, part) in enumerate(findings):
        print(f"  {kind:5} {start / RATE:6.2f}–{end / RATE:.2f} s, {part:.0%} of the screen")
        if given.sheets:
            given.sheets.mkdir(parents=True, exist_ok=True)
            sheet(frames, start, end, given.sheets / f"{pathlib.Path(given.video).stem[-24:]}-{n + 1}-{kind}.png")
    sys.exit(1 if findings else 0)

if __name__ == "__main__": main()
