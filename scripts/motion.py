#!/usr/bin/env python3
"""Finds possible animation glitches in a screen recording: python3 scripts/motion.py VIDEO [--sheets FOLDER]

Splits the recording into animations and reports in each:
  back    part of the screen changed and then returned to its first state, such as a row that collapses and reappears
  jump    a large part of the screen changed within one or two frames, without an animation
  stall   the animation stopped for a few frames before it continued

The script can't know which changes are intended. With --sheets it saves a contact sheet of frames for each finding, so that
you can check it. Record at 60 frames per second and wait a second between taps. Requires ffmpeg, numpy and Pillow.
"""
import argparse, json, pathlib, subprocess, sys
import numpy as np
from PIL import Image, ImageDraw

FRAME_RATE = 60
FRAME_WIDTH = 180           # The recording is scaled down to this width, in pixels.
TILE_SIZE = 6               # Frames are compared by the average colour of tiles of this size, in pixels.
COLOR_TOLERANCE = 6         # Tiles count as equal up to this difference in each colour channel, of 255.
MOTION_THRESHOLD = 0.004    # Changes in a smaller fraction of the screen are ignored: clocks, spinners, compression noise.
FINDING_THRESHOLD = 0.06    # A finding must cover at least this fraction of the screen.
STILL_FRAMES = 9            # An animation ends after this many frames without motion.

def read_frames(video):
    probe = ["ffprobe", "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=width,height:stream_side_data=rotation", "-of", "json", video]
    size = json.loads(subprocess.check_output(probe))["streams"][0]
    width, height = size["width"], size["height"]
    if any(abs(data.get("rotation", 0)) == 90 for data in size.get("side_data_list", [])): width, height = height, width
    scaled_height = round(FRAME_WIDTH * height / width / TILE_SIZE) * TILE_SIZE
    filters = f"fps={FRAME_RATE},scale={FRAME_WIDTH}:{scaled_height}:flags=area"
    decode = ["ffmpeg", "-v", "error", "-i", video, "-vf", filters, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    raw = subprocess.run(decode, stdout=subprocess.PIPE, check=True).stdout
    return np.frombuffer(raw, np.uint8).reshape(-1, scaled_height, FRAME_WIDTH, 3)

def average_tiles(frames):
    count, height, width, _ = frames.shape
    rows, columns = height // TILE_SIZE, width // TILE_SIZE
    tiles = frames.astype(np.float32).reshape(count, rows, TILE_SIZE, columns, TILE_SIZE, 3).mean((2, 4))
    # The status bar at the top is left out, because its clock and battery level change.
    return tiles[:, round(rows * 0.06):]

def color_difference(a, b): return np.abs(a - b).max(-1)

def changed_fraction(a, b): return float((color_difference(a, b) > COLOR_TOLERANCE).mean())

def find_animations(tiles):
    """Returns how much of the screen changed in each frame, and the first and last frame of each animation."""
    changes = np.array([0.0] + [changed_fraction(tiles[i - 1], tiles[i]) for i in range(1, len(tiles))])
    animations, start, still_frames = [], None, 0
    for i, change in enumerate(changes):
        if change > MOTION_THRESHOLD:
            start, still_frames = i if start is None else start, 0
        elif start is not None:
            still_frames += 1
            if still_frames >= STILL_FRAMES:
                animations.append((start, i - still_frames))
                start = None
    if start is not None: animations.append((start, len(tiles) - 1))
    return changes, animations

def find_glitches(tiles):
    changes, animations = find_animations(tiles)
    findings = []
    for start, end in animations:
        before, after = tiles[start - 1], tiles[end]
        has_returned = color_difference(before, after) <= COLOR_TOLERANCE
        has_changed = color_difference(tiles[start:end + 1], before) > 4 * COLOR_TOLERANCE
        returned_fraction = (has_changed & has_returned).mean((1, 2)).max()
        if returned_fraction > FINDING_THRESHOLD: findings.append(("back", start, end, float(returned_fraction)))
        largest_change = changes[start:end + 1].max()
        if end - start <= 1 and largest_change > FINDING_THRESHOLD: findings.append(("jump", start, end, float(largest_change)))
        still_frames = 0
        for i in range(start, end + 1):
            still_frames = still_frames + 1 if changes[i] <= MOTION_THRESHOLD / 4 else 0
            # Large changes are required before and after the stall, because animations slow down at the end on purpose.
            next_change = changes[i + 1:i + 5].max(initial=0)
            if still_frames == 4 and changes[max(start, i - 7):i - 3].max() > FINDING_THRESHOLD and next_change > FINDING_THRESHOLD:
                findings.append(("stall", i - 3, i, float(next_change)))
    # The change and the return can also be two animations with a short pause between them.
    for (first_start, first_end), (second_start, second_end) in zip(animations, animations[1:]):
        if second_start - first_end > FRAME_RATE * 0.75: continue
        before, between, after = tiles[first_start - 1], tiles[first_end], tiles[second_end]
        has_returned = (color_difference(before, after) <= COLOR_TOLERANCE) & (color_difference(before, between) > 4 * COLOR_TOLERANCE)
        if has_returned.mean() > FINDING_THRESHOLD: findings.append(("back", first_start, second_end, float(has_returned.mean())))
    return animations, sorted(findings, key=lambda finding: finding[1])

def save_contact_sheet(frames, start, end, path):
    """Saves an image with up to 24 frames from shortly before `start` until shortly after `end`."""
    first, last = max(0, start - 3), min(len(frames) - 1, end + 6)
    selected = np.unique(np.linspace(first, last, 24).round().astype(int))
    height = frames.shape[1]
    sheet = Image.new("RGB", (12 * (FRAME_WIDTH + 4), -(-len(selected) // 12) * (height + 16)))
    draw = ImageDraw.Draw(sheet)
    for position, index in enumerate(selected):
        x, y = position % 12 * (FRAME_WIDTH + 4), position // 12 * (height + 16)
        sheet.paste(Image.fromarray(frames[index]), (x, y + 14))
        draw.text((x + 2, y + 1), f"{index / FRAME_RATE:.2f} s", fill="white")
    sheet.save(path)

def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("video"); parser.add_argument("--sheets", type=pathlib.Path)
    arguments = parser.parse_args()
    frames = read_frames(arguments.video)
    animations, findings = find_glitches(average_tiles(frames))
    print(f"{arguments.video}: {len(frames) / FRAME_RATE:.1f} s, {len(animations)} animations, {len(findings)} possible glitches")
    for number, (kind, start, end, fraction) in enumerate(findings, 1):
        print(f"  {kind:5} {start / FRAME_RATE:6.2f}–{end / FRAME_RATE:.2f} s, {fraction:.0%} of the screen")
        if arguments.sheets:
            arguments.sheets.mkdir(parents=True, exist_ok=True)
            save_contact_sheet(frames, start, end, arguments.sheets / f"{pathlib.Path(arguments.video).stem[-24:]}-{number}-{kind}.png")
    sys.exit(1 if findings else 0)

if __name__ == "__main__": main()
