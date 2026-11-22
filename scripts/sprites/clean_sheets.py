#!/usr/bin/env python3
"""Clean the AI-generated sprite sheets of one species for the overlay.

The untouched originals live in assets/sprites/<species>/ (outside the Vite build). This script writes
the cleaned sheets to public/sprites/<species>/ together with sheets.json, which describes them.
Requires Python 3 with numpy, scipy and Pillow:

    python3 scripts/sprites/clean_sheets.py                      # the rabbit (default folders)
    python3 scripts/sprites/clean_sheets.py --species maltese

What happens to every frame. The drawing itself is never redrawn, warped or resampled:

1. Chroma-key leftovers become transparent. The generator keyed out a green background and left
   dark-green pockets between ears, legs and tail, plus a faint green tint on edge pixels. Pockets
   are unmixed from the key colour; edge pixels only lose their green tint and keep their alpha.
   Intentional green effects (the sleep sheet's "zzz") are kept.
2. Frames 1-31 get frame 0's colours. The generator tinted every frame after the first pink.
   Per channel, the frame's fur white and outline black are mapped linearly onto frame 0's.
3. Frames move by whole pixels only:
   - A frame on the ground has its lowest body point placed on the feet line. The generator let
     the rabbit sink into the floor (up to 24px while rolling) or float; feet cannot do that.
   - A frame in the air (jump, hop, sprint flight) keeps its drawn height above the ground.
     sheets.json records that height ("lift") so the app can let physics drive the arc instead.
   - Held frames (drag-and-drop) keep the body where the standing body was, so grabbing the
     rabbit does not make it jump away from the cursor. The dangling legs are untouched.
   - Only the jump cycle moves sideways: the generator drifted it 114px backwards. Feet that are
     planted never slide; in the air the body's centre moves smoothly between take-off and landing.
4. Every sheet is cropped to the smallest cell that holds all of its frames. Transparent pixels
   become (0, 0, 0, 0), which also hides the key colour the originals keep under transparency.

The script verifies its own output and exits with an error if any check fails.
"""

import argparse
import hashlib
import io
import json
import os
import sys
import zipfile

import numpy as np
from PIL import Image
from scipy import ndimage

CELL = 512
COLUMNS, ROWS = 8, 4
FRAMES = COLUMNS * ROWS
MARGIN = 2

# Chroma-key colour, measured from the purest leftover pixels.
KEY = np.array([20.0, 162.0, 23.0])
KEY_EXCESS = KEY[1] - max(KEY[0], KEY[2])
# Green leftovers are dark green; intentional effects ("zzz") are light, clearly green and large.
POCKET_MAX_RB = 110
GREEN_EXCESS = 12
EFFECT_MIN_EXCESS = 30
EFFECT_MIN_PIXELS = 20
# Small light-green bits next to a large effect (a "z" fading in) belong to the effect too.
EFFECT_NEIGHBOURHOOD = 30
# The rabbit has no green of its own: outside effects, green may exceed red and blue by this much at most.
# Recolouring moves the black point and would otherwise amplify a faint key tint in dark edge pixels.
GREEN_TOLERANCE = 2

# A frame whose lowest point is this far (px) above the sheet's ground level is in the air.
AIR_GAP = 8
# A ground frame keeps the previous frame's shift while its feet stay this close (px) to the line.
# Plain rounding would flip the shift by 1px whenever a foot wobbles across a half pixel.
HYSTERESIS = 0.75

# Sheets whose off-ground frames are being held up by the cursor rather than jumping.
HELD_SHEETS = {"interact/drag-and-drop-2145"}
# Sheets that travel sideways during a jump although they should play in place.
TRAVELLING_SHEETS = {"jump/locomotion-jump-cycle-2108"}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--species", default="rabbit", help="species folder name under assets/sprites/ and public/sprites/")
    parser.add_argument("--src", help="folder with the untouched originals (default: assets/sprites/<species>)")
    parser.add_argument("--out", help="folder for the cleaned sheets (default: public/sprites/<species>)")
    args = parser.parse_args()
    args.src = args.src or os.path.join("assets", "sprites", args.species)
    args.out = args.out or os.path.join("public", "sprites", args.species)

    sources = find_sources(args.src)
    prepared = {}
    for name, source in sources.items():
        if source["md5"] not in prepared:
            prepared[source["md5"]] = prepare(source)
    target = float(np.median([sheet["edges"][0] for sheet in prepared.values()]))

    os.makedirs(args.out, exist_ok=True)
    written, entries, failures = {}, {}, []
    decoded = 0
    for name, source in sources.items():
        sheet = prepared[source["md5"]]
        if source["md5"] not in written:
            result = align_and_crop(name, sheet, target)
            image_path = os.path.join(args.out, source["png"])
            os.makedirs(os.path.dirname(image_path), exist_ok=True)
            Image.fromarray(result["image"], "RGBA").save(image_path, optimize=True)
            failures += verify(name, sheet, result, target)
            decoded += result["image"].nbytes
            written[source["md5"]] = (source["png"], result)
        url, result = written[source["md5"]]
        entries[name] = describe(source, url, result)
        print(f"{name:42s} {result['cell'][0]:3d}x{result['cell'][1]:3d}  "
              f"key px {sum(sheet['keyed']):5d}  dy {min(result['dy']):+3d}..{max(result['dy']):+3d}  "
              f"dx {min(result['dx']):+4d}..{max(result['dx']):+4d}  "
              f"air {result['states'].count('air'):2d}  held {result['states'].count('held'):2d}"
              + ("  (same image as above)" if url != source["png"] else ""))

    manifest = {
        "generatedBy": "scripts/sprites/clean_sheets.py",
        "about": f"Cleaned {args.species} sheets. Originals: {args.src.rstrip('/')}/. Each frame lists the whole-pixel "
                 "shift applied to it (dx, dy), whether it is on the ground, in the air or held, and how far "
                 "its lowest body point is above the feet line (lift, px, in this cell).",
        "sheets": entries,
    }
    with open(os.path.join(args.out, "sheets.json"), "w") as handle:
        json.dump(manifest, handle, indent=2)
        handle.write("\n")

    print(f"\nfeet line in the original cells: y = {target:.2f}")
    print(f"decoded size of all sheets: {decoded / 1e6:.1f} MB (originals: {len(prepared) * CELL * CELL * FRAMES * 4 / 1e6:.0f} MB)")
    if failures:
        print(f"\nVERIFICATION FAILED ({len(failures)} problems):")
        for failure in failures[:20]:
            print("  " + failure)
        if len(failures) > 20:
            print(f"  ... and {len(failures) - 20} more")
        sys.exit(1)
    print("verification passed")


# ---------------------------------------------------------------- reading


def find_sources(folder):
    """Every sheet under folder/<group>/, keyed by "<group>/<name>". A zip is read only when its PNG is not next to it."""
    sources = {}
    for group in sorted(os.listdir(folder)):
        group_path = os.path.join(folder, group)
        if not os.path.isdir(group_path):
            continue
        for file in sorted(os.listdir(group_path)):
            stem, extension = os.path.splitext(file)
            if extension not in (".png", ".zip"):
                continue
            png = f"{group}/{stem}.png"
            if extension == ".zip" and os.path.exists(os.path.join(folder, png)):
                continue
            path = os.path.join(group_path, file)
            data, fps = read_sheet(path)
            name = f"{group}/{stem.rsplit('-spritesheet', 1)[0]}"
            sources[name] = {"path": os.path.relpath(path, folder), "png": png, "data": data, "fps": fps, "md5": hashlib.md5(data).hexdigest()}
    return sources


def read_sheet(path):
    """PNG bytes and frame rate. The frame rate comes from the generator's manifest in the zip next to the PNG."""
    zip_path = os.path.splitext(path)[0] + ".zip"
    fps = 8
    data = None
    if os.path.exists(zip_path):
        with zipfile.ZipFile(zip_path) as archive:
            names = archive.namelist()
            manifest = next((n for n in names if n.endswith("manifest.json")), None)
            if manifest:
                fps = json.loads(archive.read(manifest)).get("animation", {}).get("fps", fps)
            if path.endswith(".zip"):
                data = archive.read(next(n for n in names if n.endswith(".png")))
    if data is None:
        with open(path, "rb") as handle:
            data = handle.read()
    return data, fps


def frames_of(data):
    sheet = np.asarray(Image.open(io.BytesIO(data)).convert("RGBA")).astype(np.float64)
    if sheet.shape[:2] != (CELL * ROWS, CELL * COLUMNS):
        raise ValueError(f"unexpected sheet size {sheet.shape[1]}x{sheet.shape[0]}")
    return [sheet[(i // COLUMNS) * CELL:(i // COLUMNS + 1) * CELL, (i % COLUMNS) * CELL:(i % COLUMNS + 1) * CELL].copy() for i in range(FRAMES)]


# ---------------------------------------------------------------- colour


def green_excess(rgb):
    return rgb[..., 1] - np.maximum(rgb[..., 0], rgb[..., 2])


def effect_mask(frame):
    """Intentional coloured effects that are not part of the rabbit: light-green "zzz" and yellow sparkles."""
    rgb = frame[..., :3]
    zzz = (rgb[..., 1] > rgb[..., 0] + 25) & (rgb[..., 0] > 100)
    sparkle = (rgb[..., 2] < rgb[..., 0] - 50) & (rgb[..., 0] > 200)
    return zzz | sparkle


def remove_key(frame):
    """Clear chroma-key leftovers. Returns the frame, how many pixels changed and the protected effect area."""
    rgb, alpha = frame[..., :3], frame[..., 3]
    excess = green_excess(rgb)
    light = np.maximum(rgb[..., 0], rgb[..., 2]) >= POCKET_MAX_RB
    effect_like = (alpha > 0) & light & (excess >= EFFECT_MIN_EXCESS)
    protect = np.zeros(alpha.shape, dtype=bool)
    labels, count = ndimage.label(effect_like, structure=np.ones((3, 3)))
    if count:
        ids = np.arange(1, count + 1)
        sizes = ndimage.sum(effect_like, labels, ids)
        effect = np.isin(labels, ids[sizes >= EFFECT_MIN_PIXELS])
        if effect.any():
            zone = ndimage.distance_transform_edt(~effect) <= EFFECT_NEIGHBOURHOOD
            faint = (alpha > 0) & light & (excess > GREEN_TOLERANCE)
            protect = ndimage.binary_dilation((effect_like | faint) & zone, structure=np.ones((3, 3)), iterations=2)

    # Pockets: opaque and strongly green. They and their rims are unmixed from the key colour.
    core = (alpha >= 200) & (excess > 40) & ~protect
    unmix = ndimage.binary_dilation(core, structure=np.ones((3, 3)), iterations=2) & (alpha > 0) & (excess > 0) & ~protect
    # Elsewhere a faint green tint only loses its green; alpha stays so the outline keeps its weight.
    spill = (alpha > 0) & (excess > GREEN_EXCESS / 2) & ~unmix & ~protect

    out = frame.copy()
    t = np.clip(excess / KEY_EXCESS, 0.0, 1.0)
    keep = np.clip(1.0 - t, 1e-6, 1.0)[..., None]
    unmixed = np.clip((rgb - t[..., None] * KEY) / keep, 0, 255)
    unmixed[..., 1] = np.minimum(unmixed[..., 1], np.maximum(unmixed[..., 0], unmixed[..., 2]))
    out[..., :3] = np.where(unmix[..., None], unmixed, out[..., :3])
    out[..., 3] = np.where(unmix, alpha * (1.0 - t), alpha)
    despilled = rgb.copy()
    despilled[..., 1] = np.maximum(rgb[..., 0], rgb[..., 2])
    out[..., :3] = np.where(spill[..., None], despilled, out[..., :3])
    out[out[..., 3] <= 0.5] = 0
    return out, int((unmix | spill).sum()), protect


def limit_green(frame, protect):
    """Outside effects, green never exceeds red and blue by more than GREEN_TOLERANCE."""
    out = frame.copy()
    limit = np.maximum(out[..., 0], out[..., 2]) + GREEN_TOLERANCE
    out[..., 1] = np.where((out[..., 3] > 0) & ~protect, np.minimum(out[..., 1], limit), out[..., 1])
    return out


def white_and_black(frame):
    """Median fur white and outline black of a frame."""
    rgb, alpha = frame[..., :3], frame[..., 3]
    lum = rgb.mean(axis=2)
    neutral = (alpha == 255) & ((rgb.max(axis=2) - rgb.min(axis=2)) < 30)
    return np.median(rgb[neutral & (lum > 215)], axis=0), np.median(rgb[neutral & (lum < 50)], axis=0)


def recolour(frame, white_ref, black_ref):
    white, black = white_and_black(frame)
    out = frame.copy()
    out[..., :3] = np.clip(black_ref + (frame[..., :3] - black) * (white_ref - black_ref) / (white - black), 0, 255)
    return out


def prepare(source):
    """Key removal and recolouring, rounded to 8 bits. Measures every frame for alignment."""
    frames = frames_of(source["data"])
    keyed, counts, protects = zip(*(remove_key(frame) for frame in frames))
    white_ref, black_ref = white_and_black(keyed[0])
    recoloured = [keyed[0]] + [recolour(frame, white_ref, black_ref) for frame in keyed[1:]]
    cleaned = [np.rint(limit_green(frame, protect)) for frame, protect in zip(recoloured, protects)]
    for frame in cleaned:
        frame[frame[..., 3] == 0] = 0
    return {
        "frames": cleaned,
        "protected": list(protects),
        "keyed": list(counts),
        "edges": [lowest_edge(frame) for frame in cleaned],
        "centres": [body_centre(frame) for frame in cleaned],
    }


# ---------------------------------------------------------------- measuring


def body_alpha(frame):
    """Alpha of the rabbit alone, without effects."""
    return np.where(effect_mask(frame), 0.0, frame[..., 3]) / 255.0


def lowest_edge(frame):
    """Sub-pixel y of the bottom edge of the body: integrated coverage down the lowest columns."""
    alpha = body_alpha(frame)
    solid = alpha > 0.5
    rows = np.nonzero(solid.sum(axis=1) >= 2)[0]
    bottom = int(rows.max())
    start = bottom - 6
    columns = np.nonzero(solid[bottom - 2:bottom + 1].any(axis=0) & (alpha[start] > 0.98))[0]
    if len(columns) == 0:
        return bottom + 0.5
    edges = start + alpha[start:, columns].sum(axis=0)
    return float(np.sort(edges)[-3:].mean())


def body_centre(frame):
    ys, xs = np.nonzero(body_alpha(frame) > 0.5)
    return float(xs.mean()), float(ys.mean())


# ---------------------------------------------------------------- aligning


def classify(name, edges):
    """Frame 0 is the generator's shared standing pose, so it is always on the ground."""
    ground = np.percentile(edges[1:], 75)
    off = "held" if name in HELD_SHEETS else "air"
    return ["ground" if i == 0 or edge >= ground - AIR_GAP else off for i, edge in enumerate(edges)]


def vertical_shifts(name, sheet, states, target):
    edges = sheet["edges"]
    dy = [None] * FRAMES
    previous = None
    for i in range(FRAMES):
        if states[i] != "ground":
            continue
        if previous is not None and abs(target - (edges[i] + previous)) <= HYSTERESIS:
            dy[i] = previous
        else:
            dy[i] = int(round(target - edges[i]))
        previous = dy[i]

    for start, end in blocks(states):
        if states[start] == "held":
            # The body stays where the standing body (frame 0) was; the legs dangle below.
            centre = np.mean([sheet["centres"][i][1] for i in range(start, end)])
            shift = int(round(sheet["centres"][0][1] + dy[0] - centre))
            for i in range(start, end):
                dy[i] = shift
            continue
        before, after = neighbours(states, start, end)
        for i in range(start, end):
            if before is None or after is None:
                dy[i] = dy[after if before is None else before]
            else:
                t = (i - before) / (after - before)
                dy[i] = int(round(dy[before] + (dy[after] - dy[before]) * t))
    return dy


def horizontal_shifts(name, sheet, states):
    dx = [0] * FRAMES
    if name not in TRAVELLING_SHEETS:
        return dx
    centres = [x for x, _ in sheet["centres"]]
    air = blocks(states)
    if len(air) != 1:
        raise ValueError(f"{name}: expected one jump, found {len(air)}")
    start, end = air[0]
    before, after = start - 1, end
    # Feet planted after landing stay where the feet were before take-off: the final standing pose matches frame 0.
    landing = int(round(centres[0] - centres[FRAMES - 1]))
    for i in range(after, FRAMES):
        dx[i] = landing
    # In the air the body's centre moves smoothly from take-off to landing.
    for i in range(start, end):
        t = (i - before) / (after - before)
        wanted = centres[before] + (centres[after] + landing - centres[before]) * t
        dx[i] = int(round(wanted - centres[i]))
    return dx


def blocks(states):
    """Runs of consecutive frames that are not on the ground, as (start, end) with end exclusive."""
    runs, start = [], None
    for i, state in enumerate(states + ["ground"]):
        if state != "ground" and start is None:
            start = i
        elif state == "ground" and start is not None:
            runs.append((start, i))
            start = None
    return runs


def neighbours(states, start, end):
    """Nearest ground frames around a block, ignoring frame 0 (the shared reference pose every sheet starts from)."""
    before = next((i for i in range(start - 1, 0, -1) if states[i] == "ground"), None)
    after = next((i for i in range(end, FRAMES) if states[i] == "ground"), None)
    return before, after


def align_and_crop(name, sheet, target):
    states = classify(name, sheet["edges"])
    dy = vertical_shifts(name, sheet, states, target)
    dx = horizontal_shifts(name, sheet, states)

    pad = CELL
    size = CELL + 2 * pad
    covered = np.zeros((size, size), dtype=bool)
    for frame, x, y in zip(sheet["frames"], dx, dy):
        covered[pad + y:pad + y + CELL, pad + x:pad + x + CELL] |= frame[..., 3] > 0
    ys, xs = np.nonzero(covered)
    left, top = xs.min() - MARGIN, ys.min() - MARGIN
    width, height = xs.max() + 1 + MARGIN - left, ys.max() + 1 + MARGIN - top

    image = np.zeros((height * ROWS, width * COLUMNS, 4), dtype=np.uint8)
    for i, (frame, x, y) in enumerate(zip(sheet["frames"], dx, dy)):
        canvas = np.zeros((size, size, 4), dtype=np.uint8)
        canvas[pad + y:pad + y + CELL, pad + x:pad + x + CELL] = frame.astype(np.uint8)
        r, c = divmod(i, COLUMNS)
        image[r * height:(r + 1) * height, c * width:(c + 1) * width] = canvas[top:top + height, left:left + width]
    # Original cell (0, 0) lands at (pad - left, pad - top) in the new cell.
    origin = (int(pad - left), int(pad - top))
    anchor_x = sheet["centres"][0][0] + origin[0]
    anchor_y = target + origin[1]
    lift = [round(float(target - (edge + y)), 1) for edge, y in zip(sheet["edges"], dy)]
    return {"image": image, "cell": (int(width), int(height)), "origin": origin, "anchor": (anchor_x, anchor_y), "dx": dx, "dy": dy, "states": states, "lift": lift}


def describe(source, url, result):
    return {
        "url": url,
        "source": source["path"],
        "sourceMd5": source["md5"],
        "columns": COLUMNS,
        "rows": ROWS,
        "cellWidth": result["cell"][0],
        "cellHeight": result["cell"][1],
        "anchorX": round(result["anchor"][0], 2),
        "anchorY": round(result["anchor"][1], 2),
        "fps": source["fps"],
        "frames": [{"dx": x, "dy": y, "state": s, "lift": l} for x, y, s, l in zip(result["dx"], result["dy"], result["states"], result["lift"])],
    }


# ---------------------------------------------------------------- checking


def verify(name, sheet, result, target):
    """Every output frame must be its cleaned frame moved by whole pixels, with nothing cut off."""
    failures = []
    width, height = result["cell"]
    ox, oy = result["origin"]
    for i, frame in enumerate(sheet["frames"]):
        r, c = divmod(i, COLUMNS)
        cell = result["image"][r * height:(r + 1) * height, c * width:(c + 1) * width].astype(np.float64)
        x0, y0 = ox + result["dx"][i], oy + result["dy"][i]
        if (frame[..., 3] > 0).sum() != (cell[..., 3] > 0).sum():
            failures.append(f"{name} frame {i}: pixels were cut off by the crop")
            continue
        placed = np.zeros_like(cell)
        protected = np.zeros(cell.shape[:2], dtype=bool)
        ys, xs = np.mgrid[0:CELL, 0:CELL]
        ty, tx = ys + y0, xs + x0
        inside = (ty >= 0) & (ty < height) & (tx >= 0) & (tx < width)
        placed[ty[inside], tx[inside]] = frame[inside]
        protected[ty[inside], tx[inside]] = sheet["protected"][i][inside]
        if not np.array_equal(placed, cell):
            failures.append(f"{name} frame {i}: output differs from the cleaned frame")
        green = (cell[..., 3] > 0) & (green_excess(cell[..., :3]) > GREEN_TOLERANCE + 1) & ~protected
        if green.any():
            failures.append(f"{name} frame {i}: {int(green.sum())} green-tinted pixels left")
        if result["states"][i] == "ground" and abs(result["lift"][i]) > HYSTERESIS + 0.05:
            failures.append(f"{name} frame {i}: feet {result['lift'][i]}px off the line")
    return failures


if __name__ == "__main__":
    main()
