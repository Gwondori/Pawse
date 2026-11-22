#!/usr/bin/env python3
"""Make the app icon source from the pet's idle pose.

Takes the first frame of the `idle` pose in public/sprites/rabbit/sprite.json, crops it to the drawing,
centres it on a transparent square with a small margin and scales it to the icon source size.
The drawing itself is not changed; scaling uses premultiplied alpha so the edges keep their colour.
Requires Python 3 with Pillow:

    python3 scripts/icons/make_app_icon.py
    npm run tauri icon src-tauri/icons/app-icon.png

The second command makes every platform's icon (icns, ico, png) from the source. The tray icon
uses the same image.
"""

import argparse
import json
import logging
import os

from PIL import Image

log = logging.getLogger("make_app_icon")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--manifest", default="public/sprites/rabbit/sprite.json", help="sprite settings of the pet")
    parser.add_argument("--pose", default="idle", help="pose whose first frame becomes the icon")
    parser.add_argument("--out", default="src-tauri/icons/app-icon.png", help="icon source to write")
    parser.add_argument("--size", type=int, default=1024, help="side of the square icon source (px)")
    parser.add_argument("--margin", type=float, default=0.06, help="empty border on each side, as a share of the side")
    args = parser.parse_args()
    logging.basicConfig(level=logging.INFO, format="%(message)s")

    frame = first_frame(args.manifest, args.pose)
    drawing = frame.crop(frame.getbbox())
    log.info("%s: drawing %dx%d px", args.pose, drawing.width, drawing.height)

    side = round(max(drawing.size) / (1 - 2 * args.margin))
    square = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    square.paste(drawing, ((side - drawing.width) // 2, (side - drawing.height) // 2))
    icon = square.convert("RGBa").resize((args.size, args.size), Image.Resampling.LANCZOS).convert("RGBA")

    os.makedirs(os.path.dirname(args.out), exist_ok=True)
    icon.save(args.out, optimize=True)
    log.info("wrote %s (%dx%d, drawing scaled %.2fx)", args.out, args.size, args.size, args.size / side)


def first_frame(manifest_path, pose):
    """Returns the first frame of the pose (intro first, then frames) as an RGBA image."""
    with open(manifest_path, encoding="utf-8") as file:
        manifest = json.load(file)
    animation = manifest["poses"][pose]
    sheet = manifest["sheets"][animation["sheet"]]
    cell_width = sheet.get("cellWidth", manifest.get("cellWidth"))
    cell_height = sheet.get("cellHeight", manifest.get("cellHeight"))
    cell = (animation.get("intro") or animation["frames"])[0]
    image = Image.open(os.path.join(os.path.dirname(manifest_path), sheet["url"])).convert("RGBA")
    left = (cell % sheet["columns"]) * cell_width
    top = (cell // sheet["columns"]) * cell_height
    return image.crop((left, top, left + cell_width, top + cell_height))


if __name__ == "__main__":
    main()
